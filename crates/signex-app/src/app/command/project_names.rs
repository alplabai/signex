//! The name side of the headless intent checks, judged on the whole project
//! (#2199): a name can reach a net from another sheet (a sheet pin, a
//! hierarchical or global label, a power port), so a one-sheet check would
//! miss a short. The edited sheet is replaced by its scratch copy in the
//! project's sheet set and the stitch before and after is compared by net
//! identity (`signex_net::project_name_changes`). The geometric extra-item
//! check stays per sheet. A loose sheet has no project: its per-sheet check
//! stands. The check is read-only and silent: no Messages line. Rules:
//! `docs/CLI.md`, "Why `allow_merge`".

use signex_net::ProjectNetChange;
use signex_types::schematic::{Point, SchematicSheet};

use crate::app::Signex;
use crate::app::project_sheets::{
    ProjectSheetSet, project_graph_quiet, project_roots, resolve_netlist_root_for, sheet_key_with,
};
use crate::app::state::scope::path_key_with;

/// What the project says about the names of an edit (#4052).
pub(super) enum ProjectNames {
    /// The project does not judge it: a loose sheet, or an edit whose nets
    /// reach no other sheet.
    NotJudged,
    /// The project cannot be read completely and a net of the edit reaches
    /// another sheet: its names there are unknown. `reason` says what kept
    /// the read from being complete; `refusal` is the edit's refusal
    /// without `allow_merge`.
    Unknown { reason: String, refusal: String },
    /// The project's nets the edit merges or renames.
    Judged(Vec<ProjectNetChange>),
}

impl ProjectNames {
    /// The verdict as the checks read it: `None` when the project did not
    /// judge (an unknown project passed with `allow_merge` included), the
    /// refusal for an unknown project without it.
    pub(super) fn allowing(
        self,
        allow_merge: bool,
    ) -> Result<Option<Vec<ProjectNetChange>>, String> {
        match self {
            Self::NotJudged => Ok(None),
            Self::Judged(changes) => Ok(Some(changes)),
            Self::Unknown { .. } if allow_merge => Ok(None),
            Self::Unknown { refusal, .. } => Err(refusal),
        }
    }

    /// Why the names on other sheets are unknown, when they are.
    pub(super) fn unknown(&self) -> Option<&str> {
        match self {
            Self::Unknown { reason, .. } => Some(reason.as_str()),
            _ => None,
        }
    }
}

impl Signex {
    /// What the project says about the names of the edit that turned the
    /// edit target into `after` at `points` (#4052): [`ProjectNames::NotJudged`]
    /// unless [`Self::project_judges_names`].
    pub(super) fn project_names(
        &self,
        after: &SchematicSheet,
        points: &[Point],
    ) -> Result<ProjectNames, String> {
        project_names(self, after, points)
    }

    /// Whether the project check judges the names of the edit that turned the
    /// edit target into `after` at `points`: the sheet is in a project and a
    /// net or bus run there reaches another sheet. Then its verdict is the
    /// only name verdict; the per-sheet one, blind to the other sheets and to
    /// names hidden behind a port, decides only otherwise (#2199).
    pub(super) fn project_judges_names(&self, after: &SchematicSheet, points: &[Point]) -> bool {
        project_judges_names(self, after, points)
    }

    /// The nets of the project that the edit, which turned the edit target into
    /// `after` at `points`, merges or renames, with whether each needs
    /// `allow_merge`; `None` when the project did not judge (a loose sheet, an
    /// edit whose nets reach no other sheet, or an incomplete project passed
    /// with `allow_merge`). When the project cannot be read completely and a
    /// net of the edit reaches another sheet, its names are unknown: refused,
    /// unless `allow_merge`.
    pub(super) fn project_name_changes(
        &self,
        after: &SchematicSheet,
        points: &[Point],
        allow_merge: bool,
    ) -> Result<Option<Vec<ProjectNetChange>>, String> {
        project_name_changes(self, after, points, allow_merge)
    }

    /// [`Self::project_name_changes`] for any edit of the target, wherever on
    /// the sheet: a sheet symbol brings its file's nets in (#2199).
    pub(super) fn project_name_changes_of(
        &self,
        after: &SchematicSheet,
        allow_merge: bool,
    ) -> Result<Option<Vec<ProjectNetChange>>, String> {
        project_name_changes_of(self, after, allow_merge)
    }

    /// Whether the netlist of the project `sheet` belongs to, stitched from
    /// its documents (open sheets live, closed ones as read first) with the
    /// naming the net-class styles use, has a net named `net` (#2549). `Err`
    /// when the closed sheets were not read yet: `run_operands` reads them
    /// and runs the command again.
    pub(crate) fn project_has_net(
        &self,
        sheet: &std::path::Path,
        net: &str,
    ) -> Result<bool, String> {
        project_has_net(self, sheet, net)
    }
}

fn project_judges_names(app: &Signex, after: &SchematicSheet, points: &[Point]) -> bool {
    let docs = &app.document_state;
    let in_project = docs
        .edit_path()
        .is_some_and(|path| docs.document_project(path).is_some());
    // Edits only add: a net or bus run that reaches no other sheet after
    // the edit reached none before, so no project name is in play.
    in_project
        && points.iter().any(|p| {
            signex_net::net_reaches_other_sheets(after, *p)
                || signex_net::bus_reaches_other_sheets(after, *p)
        })
}

fn project_names(
    app: &Signex,
    after: &SchematicSheet,
    points: &[Point],
) -> Result<ProjectNames, String> {
    if !app.project_judges_names(after, points) {
        return Ok(ProjectNames::NotJudged);
    }
    project_names_of(app, after)
}

fn project_name_changes(
    app: &Signex,
    after: &SchematicSheet,
    points: &[Point],
    allow_merge: bool,
) -> Result<Option<Vec<ProjectNetChange>>, String> {
    app.project_names(after, points)?.allowing(allow_merge)
}

fn project_name_changes_of(
    app: &Signex,
    after: &SchematicSheet,
    allow_merge: bool,
) -> Result<Option<Vec<ProjectNetChange>>, String> {
    project_names_of(app, after)?.allowing(allow_merge)
}

fn project_names_of(app: &Signex, after: &SchematicSheet) -> Result<ProjectNames, String> {
    let docs = &app.document_state;
    let Some(path) = docs.edit_path().map(std::path::Path::to_path_buf) else {
        return Ok(ProjectNames::NotJudged);
    };
    let Some(project) = docs.document_project(&path) else {
        return Ok(ProjectNames::NotJudged);
    };
    let fold = crate::app::state::project_case::fold_of(Some(project));
    let root = resolve_netlist_root_for(docs, &path);
    // The closed sheets were read off the UI thread before the edit ran.
    let mut own = app.edit_project_set(&path)?;
    let set = &mut own;
    // A list that edits several sheets changes the others while it runs:
    // each is current in its engine, not in the read (#2178).
    for other in docs.agent_edits.touched.iter().filter(|p| **p != path) {
        let Some(engine) = docs.engines.get(other) else {
            continue;
        };
        let wanted = path_key_with(other, fold);
        let spelled = set
            .sheets
            .keys()
            .find(|p| path_key_with(p, fold) == wanted)
            .cloned();
        if let Some(spelled) = spelled {
            set.sheets.insert(spelled, engine.document().clone());
        }
    }
    let complete = set.unreadable.is_empty()
        && set.absent.is_empty()
        && set.refused.is_empty()
        && set.sheets.contains_key(&root);
    if !complete {
        let reason = format!(
            "the project cannot be read completely ({})",
            unreadable_reason(set)
        );
        return Ok(ProjectNames::Unknown {
            refusal: format!(
                "{reason}, so the names on other sheets are unknown and this net reaches them; fix the project, or pass allow_merge=true to place it anyway (see docs/CLI.md, \"Why allow_merge\")"
            ),
            reason,
        });
    }
    let Some(current) = docs.edit_engine().map(|e| e.document().clone()) else {
        return Ok(ProjectNames::NotJudged);
    };
    // The walk keys a sheet by the spelling it first met (`Child.snxsch`
    // for a tab opened as `child.snxsch`): find it as the walk dedupes.
    let wanted = path_key_with(&path, fold);
    let Some(spelled) = set
        .sheets
        .keys()
        .find(|p| path_key_with(p, fold) == wanted)
        .cloned()
    else {
        let reason = "this sheet is not among the sheets the project reads";
        return Ok(ProjectNames::Unknown {
            reason: reason.to_string(),
            refusal: format!(
                "{reason}, so the names on its net are unknown; pass allow_merge=true to place it anyway (see docs/CLI.md, \"Why allow_merge\")"
            ),
        });
    };
    let base = project.dir().to_path_buf();
    // A child's names behind its port stay names on the edited sheet.
    let edited = sheet_key_with(&spelled, Some(&base), fold);
    set.sheets.insert(spelled.clone(), current);
    let before = project_graph_quiet(&set.sheets, Some(&base), Some(&root), fold);
    set.sheets.insert(spelled, after.clone());
    let after_graph = project_graph_quiet(&set.sheets, Some(&base), Some(&root), fold);
    let roots = project_roots(
        sheet_key_with(&root, Some(&base), fold),
        set,
        &before,
        Some(&base),
        fold,
    );
    let project_before = signex_net::ProjectGraph {
        sheets: &before.sheets,
        resolved: &before.resolved,
        roots: &roots,
    };
    let project_after = signex_net::ProjectGraph {
        sheets: &after_graph.sheets,
        resolved: &after_graph.resolved,
        roots: &roots,
    };
    // The verdict does not depend on the naming; an unreadable one only
    // leaves the names as written on their sheets.
    let saved = crate::app::saved_channel_naming::SavedChannelNaming::of(&project.data);
    Ok(ProjectNames::Judged(match saved.readable() {
        Some(naming) => {
            signex_net::project_name_changes_named(&project_before, &project_after, &edited, naming)
        }
        None => {
            signex_net::project_name_changes_as_written(&project_before, &project_after, &edited)
        }
    }))
}

fn project_has_net(app: &Signex, sheet: &std::path::Path, net: &str) -> Result<bool, String> {
    let project = app
        .document_state
        .document_project(sheet)
        .ok_or("the sheet belongs to no project")?;
    let set = app.edit_project_set(sheet)?;
    let stitched = crate::app::stitched_netlist::netlist_of_set_quiet(
        &set,
        Some(project.dir().to_path_buf()),
        &project.data.schematic_design.channel_naming,
    );
    Ok(stitched
        .netlist
        .is_some_and(|netlist| signex_net::netlist_has_net(&netlist, net)))
}

/// The first change that needs `allow_merge`.
pub(super) fn needing_merge(changes: &[ProjectNetChange]) -> Option<&ProjectNetChange> {
    changes.iter().find(|change| change.needs_allow_merge)
}

/// The names the changed nets now carry only through a child's hierarchical
/// label, sorted.
pub(super) fn aliases_of(changes: &[ProjectNetChange]) -> Vec<String> {
    let aliases: std::collections::BTreeSet<&String> =
        changes.iter().flat_map(|change| &change.aliases).collect();
    aliases.into_iter().cloned().collect()
}

/// The refusal for an edit that gives a net of the project names it did not
/// carry together: a name from another sheet counts.
pub(super) fn project_change_refusal(what: &str, at: Point, names: &[String]) -> String {
    format!(
        "a {what} at {},{} would give a net of the project the names {{{}}}, some of which reach it from other sheets; pass allow_merge=true to merge on purpose (see docs/CLI.md, \"Why allow_merge\")",
        at.x,
        at.y,
        names.join(", ")
    )
}

/// What kept the project from being read in full, for a refusal.
pub(super) fn unreadable_reason(set: &ProjectSheetSet) -> String {
    // File names only: an answer carries no path.
    let name = |path: &std::path::Path| {
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let mut parts: Vec<String> = set
        .unreadable
        .iter()
        .map(|(path, _)| format!("{} is unreadable", name(path)))
        .collect();
    parts.extend(
        set.absent
            .iter()
            .map(|path| format!("{} is missing", name(path))),
    );
    parts.extend(set.refused.iter().map(|child| {
        format!(
            "{} has a sheet reference that leaves its folder",
            name(&child.parent)
        )
    }));
    if parts.is_empty() {
        "the root sheet is not part of the project".to_string()
    } else {
        parts.join("; ")
    }
}
