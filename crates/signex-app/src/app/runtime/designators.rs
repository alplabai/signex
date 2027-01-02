//! The designators a canvas draws for the placement its tab was opened
//! through (#1151).
//!
//! A child sheet placed more than once carries a designator per placement
//! (#829). Descending through a sheet symbol records that placement for the
//! tab (#1133), and the export prints its designators; the canvas draws the
//! same ones, so the screen matches the page.

use std::collections::HashMap;

use signex_types::schematic::InstancePath;

use super::super::*;
use crate::app::core::call_context::ShownDesignators;

impl Signex {
    /// Re-resolve the active canvas's designators, clearing its content cache
    /// only when they changed.
    pub(crate) fn refresh_canvas_designators(&mut self) {
        refresh_canvas_designators(self)
    }

    /// What the active canvas's designators are a function of; `None` with no
    /// active sheet. The engine revision moves on every document change.
    fn designators_key(&self) -> Option<crate::canvas::DesignatorsKey> {
        designators_key(self)
    }

    /// What the designators of any canvas showing the sheet at `path` are a
    /// function of: the path, the engine `(instance, revision)` and the
    /// shown placement.
    pub(super) fn designators_key_for(
        &self,
        path: &std::path::Path,
    ) -> crate::canvas::DesignatorsKey {
        designators_key_for(self, path)
    }

    /// The placement whose designators the schematic at `path` shows and
    /// edits (#1200):
    /// - the tab's recorded placement while the walk still reaches the sheet
    ///   through it;
    /// - else the default placement, as the "Current page" export picks it,
    ///   so a child opened from the Projects panel shows what it prints;
    /// - `None` when the walk does not reach the sheet (or no project
    ///   hierarchy is known for it), and then `reference` is shown.
    ///
    /// The hierarchy is the one of the project owning the sheet
    /// ([`Self::hierarchy_describing`]), so an undocked window on another
    /// project's sheet resolves through that project, not the focused one's
    /// (#2021).
    pub(crate) fn shown_placement(&self, path: &std::path::Path) -> Option<InstancePath> {
        shown_placement(self, path)
    }

    /// Redraw every undocked window's and unfocused tile pane's designators
    /// from the hierarchies now known; such a canvas is otherwise only
    /// refreshed while it is the active one.
    pub(crate) fn refresh_window_designators(&mut self) {
        refresh_window_designators(self)
    }

    /// The designators the schematic at `path` shows at its
    /// [shown placement](Self::shown_placement), for the symbols where they
    /// differ from `reference`. Empty when there is no such placement or
    /// `path` has no engine.
    pub(crate) fn designators_for_path(
        &self,
        path: &std::path::Path,
    ) -> HashMap<uuid::Uuid, String> {
        designators_for_path(self, path)
    }

    /// Whether the Navigator's walk saw the whole project and found the sheet
    /// at `path` placed at most once (#1200), and no other open project reaches
    /// it (#1224).
    pub(crate) fn known_single_placement(&self, path: &std::path::Path) -> bool {
        known_single_placement(self, path)
    }

    /// The commands that set `symbol`'s designator to `value` on the active
    /// tab, applied as one undo step:
    /// - by default, the instance entry of the shown placement, so the edit
    ///   changes what this tab shows and exports and every other placement
    ///   keeps its designator;
    /// - on a sheet the walk saw *completely* and found placed once (or not
    ///   at all), the symbol's own `reference`, dropping that placement's
    ///   entry if it has one, so a simple design keeps a simple file (#1200).
    ///   An incomplete walk (an unreadable or missing sheet on the way, a
    ///   cut-off) may hide other placements that read `reference`, so it
    ///   never takes this branch. Nor does a sheet another open project
    ///   reaches (or might reach, through a sheet it has not read), since
    ///   that project reads `reference` for its own placement (#1224). The
    ///   check only sees open projects, so a second open project whose walk
    ///   is incomplete forces the entry branch for every sheet, shared or
    ///   not: safe, at the cost of a less simple file;
    /// - with no placement shown (or the root chain), `reference`, except on
    ///   a project's sheet whose hierarchy is not known yet: it may be placed
    ///   more than once, so the edit is refused: `Err` carries the reason
    ///   (`designator_write_refusal`, #2021), also logged to Messages (#4063).
    ///
    /// `Ok(vec![])` means no schematic is active.
    pub(crate) fn designator_edit_commands(
        &self,
        symbol: uuid::Uuid,
        value: String,
    ) -> Result<Vec<signex_engine::Command>, String> {
        designator_edit_commands(self, symbol, value)
    }

    /// Whose designators the sheet at `path` shows, for an edit that sets
    /// one there.
    pub(crate) fn shown_designators(&self, path: &std::path::Path) -> ShownDesignators {
        shown_designators(self, path)
    }

    /// Does another open project reach the sheet at `path`, or has some other
    /// project's walk not read every sheet (so it may)? Either way the file's
    /// `reference` is read by placements this project cannot see, so an edit
    /// must not write it (#1224). Only open projects can be consulted; the
    /// fold is the widest any open project uses, since folding only reports
    /// more sharing.
    pub(crate) fn shared_with_another_open_project(&self, path: &std::path::Path) -> bool {
        shared_with_another_open_project(self, path)
    }

    /// [`Self::shared_with_another_open_project`] for a caller that knows the
    /// owning project (a dialog opened for it), so a sheet reached only
    /// through the hierarchy, in no declared page list, is still judged.
    pub(crate) fn shared_with_project_other_than(
        &self,
        owner: crate::app::state::ProjectId,
        path: &std::path::Path,
    ) -> bool {
        shared_with_project_other_than(self, owner, path)
    }

    /// The open project other than `owner` that reaches `path`, when one
    /// does: `Some(Some(id))`, or `Some(None)` when another project's walk
    /// is incomplete so it may; `None` when no other project holds it. The
    /// one judgement behind [`Self::shared_with_project_other_than`], for a
    /// refusal that names the other project (#3401 Q11).
    pub(crate) fn project_sharing(
        &self,
        owner: crate::app::state::ProjectId,
        path: &std::path::Path,
    ) -> Option<Option<crate::app::state::ProjectId>> {
        project_sharing(self, owner, path)
    }

    /// `symbol`'s designator as the active tab shows it.
    pub(crate) fn shown_designator<'a>(
        &'a self,
        symbol: &'a signex_types::schematic::Symbol,
    ) -> &'a str {
        shown_designator(self, symbol)
    }
}

fn refresh_canvas_designators(app: &mut Signex) {
    let key = app.designators_key();
    if key.is_some() && app.interaction_state.active_canvas().designators_key == key {
        return;
    }
    let designators = match app.document_state.active_path.clone() {
        Some(path) => app.designators_for_path(&path),
        None => HashMap::new(),
    };
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.designators_key = key;
    if canvas.designators != designators {
        canvas.designators = designators;
        canvas.clear_content_cache();
    }
}

fn designators_key(app: &Signex) -> Option<crate::canvas::DesignatorsKey> {
    let path = app.document_state.active_path.as_deref()?;
    Some(app.designators_key_for(path))
}

fn designators_key_for(app: &Signex, path: &std::path::Path) -> crate::canvas::DesignatorsKey {
    let engine = app
        .document_state
        .engines
        .get(path)
        .map(|engine| (engine.instance_id(), engine.revision()));
    (path.to_path_buf(), engine, app.shown_placement(path))
}

fn shown_placement(app: &Signex, path: &std::path::Path) -> Option<InstancePath> {
    let recorded = app.document_view.tab_placements.get(path);
    let Some((hierarchy, _)) = app.hierarchy_describing(path) else {
        return recorded.cloned();
    };
    let live = hierarchy.placements_of(path);
    match recorded {
        Some(recorded) if live.contains(recorded) => Some(recorded.clone()),
        _ => crate::app::state::default_placement(live),
    }
}

fn refresh_window_designators(app: &mut Signex) {
    let windows: Vec<_> = app
        .ui_state
        .windows
        .iter()
        .filter_map(|(id, kind)| match kind {
            crate::app::state::WindowKind::UndockedTab { path, .. } => Some((*id, path.clone())),
            _ => None,
        })
        .collect();
    for (id, path) in windows {
        let designators = app.designators_for_path(&path);
        if let Some(canvas) = app.interaction_state.canvases.get_mut(&id)
            && canvas.designators != designators
        {
            canvas.designators = designators;
            canvas.clear_content_cache();
        }
    }
    // The unfocused tile panes' sheets too (#2249).
    let panes: Vec<_> = app
        .interaction_state
        .tile_panes
        .schematic
        .keys()
        .cloned()
        .collect();
    for path in panes {
        let designators = app.designators_for_path(&path);
        // Every pane on the sheet (#3251).
        for canvas in app.interaction_state.tile_panes.schematic.all_mut(&path) {
            if canvas.designators != designators {
                canvas.designators = designators.clone();
                canvas.clear_content_cache();
            }
        }
    }
}

fn designators_for_path(app: &Signex, path: &std::path::Path) -> HashMap<uuid::Uuid, String> {
    let (Some(placement), Some(engine)) = (
        app.shown_placement(path),
        app.document_state.engines.get(path),
    ) else {
        return HashMap::new();
    };
    engine
        .document()
        .symbols
        .iter()
        .filter(|symbol| symbol.retargets_designator_in(&placement))
        .map(|symbol| (symbol.uuid, symbol.designator_in(&placement).to_string()))
        .collect()
}

fn known_single_placement(app: &Signex, path: &std::path::Path) -> bool {
    !app.shared_with_another_open_project(path)
            // A pending hierarchy may predate an edit that added a placement.
            && app
                .hierarchy_describing(path)
                .is_some_and(|(h, settled)| {
                    settled && h.is_complete() && h.placements_of(path).len() <= 1
                })
}

fn designator_edit_commands(
    app: &Signex,
    symbol: uuid::Uuid,
    value: String,
) -> Result<Vec<signex_engine::Command>, String> {
    let Some(sheet) = app.document_state.active_path.as_deref() else {
        return Ok(Vec::new());
    };
    let shown = app.shown_designators(sheet);
    (app.document_state)
        .designator_commands(sheet, symbol, &value, &shown)
        .map_err(|why| {
            log_designator_refusal(why);
            why.to_string()
        })
}

/// Say in Messages why a designator was not written.
pub(crate) fn log_designator_refusal(why: &str) {
    crate::diagnostics::log_warning(format!("Designator edit refused: {why}."));
}

fn shown_designators(app: &Signex, path: &std::path::Path) -> ShownDesignators {
    let placement = app.shown_placement(path);
    let write_refusal = match &placement {
        Some(_) => None,
        None => app.designator_write_refusal(path),
    };
    ShownDesignators {
        known_single: app.known_single_placement(path),
        placement,
        write_refusal,
    }
}

fn shared_with_another_open_project(app: &Signex, path: &std::path::Path) -> bool {
    let doc = &app.document_state;
    let Some(owner) = doc.document_project(path).map(|p| p.id) else {
        return false;
    };
    app.shared_with_project_other_than(owner, path)
}

fn shared_with_project_other_than(
    app: &Signex,
    owner: crate::app::state::ProjectId,
    path: &std::path::Path,
) -> bool {
    app.project_sharing(owner, path).is_some()
}

fn project_sharing(
    app: &Signex,
    owner: crate::app::state::ProjectId,
    path: &std::path::Path,
) -> Option<Option<crate::app::state::ProjectId>> {
    let doc = &app.document_state;
    let index = doc.projects.iter().position(|p| p.id == owner)?;
    let mut fold = doc.fold_for_project(owner);
    fold.fold_case |= doc.projects.iter().any(|p| p.case_fold.fold_case);
    let reach = doc.lexical_reach_sets(fold);
    if reach.reached_by_other(index, path) {
        let other = (doc.projects.iter().enumerate())
            .find(|(at, _)| *at != index && reach.reached_by(*at, path))
            .map(|(_, project)| project.id);
        return Some(other);
    }
    reach.other_walk_incomplete(index).then_some(None)
}

fn shown_designator<'a>(app: &'a Signex, symbol: &'a signex_types::schematic::Symbol) -> &'a str {
    app.interaction_state
        .active_canvas()
        .designators
        .get(&symbol.uuid)
        .map_or(symbol.reference.as_str(), String::as_str)
}
