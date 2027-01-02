//! What a sheet-symbol file brings into the sheet it is placed on (#2199,
//! #1276): the facts the rules in `signex_engine::check_sheet_file` judge (the
//! sheets around the edit as a graph, the sheets above it, a link out of the
//! project folder) and the names it brings in. Everything is judged on what
//! the edit read before it ran (`state/edit_reads.rs`); sheets are matched by
//! their folded key. The GUI's Create Sheet Symbol From Sheet and the commands
//! share this path. Rules: `docs/CLI.md`, "Placing parts and hierarchy".

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_engine::{
    Command, SheetFilePlacement, SheetFileRefusal, SheetGraph, SheetGraphNode, SubtreeFacts,
};
use signex_types::schematic::{Point, SchematicSheet};

use super::DocumentState;
use super::child_sheet_path::{reference_from, resolve_new_sheet_path};
use super::placement_checks::sheet_after;
use super::project_case::fold_of;
use super::project_names::{needing_merge, project_change_refusal, unreadable_reason};
use crate::app::core::call_context::CallContext;
use crate::app::project_sheets::{
    project_pages, resolve_child_reference_quiet, resolve_netlist_root_for,
};
use crate::app::sheet_hierarchy::{CaseFold, build_sheet_hierarchy, normalised_key};

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The graph node of `sheet`, read from `path`.
fn read_node(
    path: &Path,
    sheet: &SchematicSheet,
    fold: CaseFold,
    in_project: bool,
) -> SheetGraphNode {
    let dir = path.parent().unwrap_or_else(|| Path::new(""));
    let children = sheet
        .child_sheets
        .iter()
        .filter_map(|child| resolve_child_reference_quiet(dir, &child.filename).ok())
        .map(|next| normalised_key(&next, fold))
        .collect();
    SheetGraphNode::Read {
        name: file_name(path),
        children,
        reaching_names: signex_engine::carries_reaching_name(sheet),
        in_project,
    }
}

impl DocumentState {
    /// The folder the child files of `sheet` stay in: its project's, else its
    /// own.
    pub(crate) fn project_folder(&self, sheet: &Path) -> PathBuf {
        self.document_project(sheet).map_or_else(
            || {
                sheet
                    .parent()
                    .unwrap_or_else(|| Path::new(""))
                    .to_path_buf()
            },
            |project| project.dir().to_path_buf(),
        )
    }

    /// Refuse a sync with the child file at `path` that `place_sheet_symbol`
    /// would refuse for its place: one a link leads out of the project folder.
    pub(crate) fn refuse_child_place(&self, path: &Path) -> Result<(), String> {
        if self.prefetched_escape(path)? {
            return Err(SheetFileRefusal::EscapesProject.to_string());
        }
        Ok(())
    }

    /// The child file `file` names from the folder of `sheet`, checked without
    /// a read: the project folder, the file's path and its reference. Refused
    /// unless it is a `.snxsch` inside the project folder.
    pub(crate) fn child_file_target(
        &self,
        sheet: &Path,
        file: &str,
    ) -> Result<(PathBuf, PathBuf, String), String> {
        let parent_dir = sheet.parent().unwrap_or_else(|| Path::new(""));
        let project_dir = self.project_folder(sheet);
        let fold = fold_of(self.document_project(sheet));
        let path = resolve_new_sheet_path(parent_dir, &project_dir, file, fold)
            .map_err(|why| format!("`file`: {why}"))?;
        let reference = reference_from(parent_dir, &path, fold);
        Ok((project_dir, path, reference))
    }

    /// The child file reference `file` on `sheet`:
    /// [`Self::child_file_target`], then the file rules of
    /// `signex_engine::check_sheet_file` (no link out of the project folder,
    /// not this sheet, one above it nor one that places it; unless
    /// `allow_merge`, no unreadable subtree and not placed already). Nothing
    /// is created or opened.
    pub(crate) fn child_file_reference<T>(
        &self,
        call: &CallContext<T>,
        sheet: &Path,
        file: &str,
        allow_merge: bool,
    ) -> Result<String, String> {
        let (_, path, reference) = self.child_file_target(sheet, file)?;
        self.check_sheet_symbol_file(call, sheet, &path, allow_merge)?;
        Ok(reference)
    }

    /// The keys of the sheets above `sheet`: in the hierarchy a window already
    /// holds for it (`call.sheets_above`; a sheet the project does not own
    /// yet), and in its project's hierarchy built from the project as the
    /// edit's checks read it (the closed sheets read before the edit ran).
    fn sheets_above_edited<T>(
        &self,
        call: &CallContext<T>,
        sheet: &Path,
        fold: CaseFold,
    ) -> Result<HashSet<String>, String> {
        let mut above = call.sheets_above.clone();
        if self.document_project(sheet).is_none() {
            return Ok(above);
        }
        let set = self.edit_project_set(sheet)?;
        let hierarchy = build_sheet_hierarchy(
            &set.sheets,
            &set.unreadable,
            &resolve_netlist_root_for(self, sheet),
            &set.pages_outside_the_hierarchy,
            set.fold,
        );
        above.extend(hierarchy.sheets_above(sheet, fold));
        Ok(above)
    }

    /// The sheets around an edit of `sheet`: the project as read (or for a
    /// loose sheet the subtree as read), then the open sheets in their live
    /// state. A sheet the read found unreadable counts as such unless open.
    fn sheet_graph(&self, sheet: &Path, fold: CaseFold) -> Result<SheetGraph, String> {
        let owned = match self.document_project(sheet) {
            Some(_) => Some(self.edit_project_set(sheet)?),
            None => None,
        };
        let in_project = owned.is_some();
        let set = owned.as_ref().or_else(|| self.prefetched_subtree());
        let mut graph = SheetGraph::default();
        let mut project_keys = HashSet::new();
        if let Some(set) = set {
            for (path, content) in &set.sheets {
                let key = normalised_key(path, fold);
                if in_project {
                    project_keys.insert(key.clone());
                }
                graph.insert(key, read_node(path, content, fold, in_project));
            }
            for (path, why) in &set.unreadable {
                let node = SheetGraphNode::Unreadable {
                    name: file_name(path),
                    why: why.clone(),
                };
                graph.insert(normalised_key(path, fold), node);
            }
        }
        for (path, engine) in &self.engines {
            let key = normalised_key(path, fold);
            let node = read_node(path, engine.document(), fold, project_keys.contains(&key));
            graph.insert(key, node);
        }
        Ok(graph)
    }

    /// The walk down `file`'s subtree from the sheet an edit acts on.
    fn file_subtree(
        &self,
        file: &Path,
        sheet: &Path,
        fold: CaseFold,
    ) -> Result<SubtreeFacts, String> {
        let graph = self.sheet_graph(sheet, fold)?;
        let (file, edited) = (normalised_key(file, fold), normalised_key(sheet, fold));
        Ok(signex_engine::subtree_facts(&graph, &file, &edited))
    }

    /// The file rules of a sheet symbol placing `path` on `sheet`
    /// (`signex_engine::check_sheet_file`): the project folder, the sheet
    /// itself, one above it, a loop at any depth and, unless `allow_merge`,
    /// an unreadable subtree and a file placed already.
    fn check_sheet_symbol_file<T>(
        &self,
        call: &CallContext<T>,
        sheet: &Path,
        path: &Path,
        allow_merge: bool,
    ) -> Result<(), String> {
        let escapes_project = self.prefetched_escape(path)?;
        let project = self.document_project(sheet);
        let fold = fold_of(project);
        let (file, edited) = (normalised_key(path, fold), normalised_key(sheet, fold));
        let above = self.sheets_above_edited(call, sheet, fold)?;
        let graph = self.sheet_graph(sheet, fold)?;
        let pages: Option<HashSet<String>> = project.map(|project| {
            project_pages(Some(project))
                .iter()
                .map(|page| normalised_key(page, fold))
                .collect()
        });
        let placement = SheetFilePlacement {
            edited: &edited,
            file: &file,
            escapes_project,
            above: &above,
            graph: &graph,
            project_pages: pages.as_ref(),
            allow_merge,
        };
        signex_engine::check_sheet_file(&placement)
            .map(|_| ())
            .map_err(|refusal| refusal.to_string())
    }

    /// The name rule (#2199 comment 6761836527) for the nets a sheet symbol's
    /// file brings into the project of `sheet`: a short or a rename of a
    /// project net is refused unless `allow_merge=true`. A file not there yet
    /// brings none. In a project that cannot be read completely the names on
    /// other sheets are unknown, so a file whose subtree carries a name that
    /// reaches other sheets is refused; one that carries none is placed. A
    /// loose sheet is not judged for names (`docs/CLI.md`).
    pub(crate) fn refuse_child_names(
        &self,
        sheet: &Path,
        command: &Command,
        path: &Path,
        at: Point,
    ) -> Result<(), String> {
        if self.document_project(sheet).is_none() {
            return Ok(());
        }
        let set = self.edit_project_set(sheet)?;
        let fold = set.fold;
        let key = normalised_key(path, fold);
        if set.absent.iter().any(|p| normalised_key(p, fold) == key) {
            return Ok(());
        }
        let root = resolve_netlist_root_for(self, sheet);
        let complete = set.unreadable.is_empty()
            && set.absent.is_empty()
            && set.refused.is_empty()
            && set.sheets.contains_key(&root);
        if !complete {
            if !self.file_subtree(path, sheet, fold)?.names {
                return Ok(());
            }
            return Err(format!(
                "the project cannot be read completely ({}), so the names on other sheets are unknown and the file's names reach them; fix the project, or pass allow_merge=true to place it anyway (see docs/CLI.md, \"Why allow_merge\")",
                unreadable_reason(&set)
            ));
        }
        let engine = (self.engines.get(sheet)).ok_or("no schematic is open")?;
        let after = sheet_after(engine.document(), std::slice::from_ref(command))?;
        let changes = self
            .project_name_changes_of(sheet, &after, false)?
            .unwrap_or_default();
        let Some(change) = needing_merge(&changes) else {
            return Ok(());
        };
        Err(project_change_refusal("sheet symbol", at, &change.names))
    }
}
