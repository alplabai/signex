//! Ctrl+Z / Ctrl+Y for net-class picks (#1220, #661).
//!
//! A pick changes the project's `.snxprj` class table, not the sheet, so it
//! enters the sheet's one undo timeline as a marker
//! ([`signex_engine::ClassPickMarker`]) that touches no sheet content. How
//! the timeline steps over one is `state/sheet_steps.rs`; the lease hook is
//! asked here.

use signex_engine::ClassPickMarker;

impl crate::app::Signex {
    /// Put a pick just applied to `project`'s table on the timeline of the
    /// sheet at `sheet`. `step` is the pick's step in the project's class
    /// history. A sheet with no engine has no timeline: nothing is recorded.
    pub(super) fn record_net_class_pick(
        &mut self,
        project: crate::app::ProjectId,
        step: signex_engine::NetClassStepId,
        sheet: Option<&std::path::Path>,
    ) {
        record_net_class_pick(self, project, step, sheet)
    }

    /// Step the active sheet's timeline over the markers on top of it
    /// (`DocumentState::step_net_class_pick`), unless the sheet is held.
    pub(crate) fn step_net_class_pick(&mut self, undoing: bool) -> bool {
        step_net_class_pick(self, undoing)
    }

    /// Why the next step of the sheet at `path` is refused when it is a live
    /// net-class pick of a project whose file a lease hook holds (#3076): the
    /// pick moves the project's class table. The caller takes no step at all,
    /// so the sheet's older edit is not stepped in its place.
    pub(crate) fn refuse_pick_if_project_leased(
        &mut self,
        path: &std::path::Path,
        undoing: bool,
    ) -> Option<String> {
        refuse_pick_if_project_leased(self, path, undoing)
    }

    /// [`Self::step_net_class_pick`] for the sheet at `path`, whether or not
    /// a window shows it (#2172).
    pub(crate) fn step_net_class_pick_on(&mut self, path: &std::path::Path, undoing: bool) -> bool {
        step_net_class_pick_on(self, path, undoing)
    }
}

fn record_net_class_pick(
    app: &mut crate::app::Signex,
    project: crate::app::ProjectId,
    step: signex_engine::NetClassStepId,
    sheet: Option<&std::path::Path>,
) {
    let Some(sheet) = sheet else {
        return;
    };
    app.end_parameter_edit_runs();
    let Some(engine) = app.document_state.engines.get_mut(sheet) else {
        return;
    };
    engine.record_class_pick(ClassPickMarker {
        project: project.raw(),
        step,
    });
    // A marker moves no save point, but an old edit may fall off the
    // depth: the tab's dirty dot follows the history.
    app.document_state.sync_history_dirty(sheet);
}

fn step_net_class_pick(app: &mut crate::app::Signex, undoing: bool) -> bool {
    let Some(path) = app.sheet_in_view().map(std::path::Path::to_path_buf) else {
        return false;
    };
    // A held sheet takes no step (#3076); the engine step refuses too.
    let kind = crate::app::document_lease::step_kind(undoing);
    if app.refuse_if_leased(&path, kind).is_some() {
        return false;
    }
    app.step_net_class_pick_on(&path, undoing)
}

fn refuse_pick_if_project_leased(
    app: &mut crate::app::Signex,
    path: &std::path::Path,
    undoing: bool,
) -> Option<String> {
    if app.extensions.is_empty() {
        return None;
    }
    let project = app.document_state.project_of_next_pick(path, undoing)?;
    let kind = crate::app::document_lease::step_kind(undoing);
    app.refuse_if_project_leased(project, kind)
}

fn step_net_class_pick_on(
    app: &mut crate::app::Signex,
    path: &std::path::Path,
    undoing: bool,
) -> bool {
    let applied = app.document_state.step_net_class_pick(path, undoing);
    if applied {
        app.refresh_panel_ctx();
    }
    applied
}
