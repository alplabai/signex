//! Ctrl+Z / Ctrl+Y for net-class picks (#1220, #661).
//!
//! A pick changes the project's `.snxprj` class table, not the sheet, so it
//! enters the sheet's one undo timeline as a marker
//! ([`signex_engine::ClassPickMarker`]) that touches no sheet content. The
//! timeline orders it against sheet edits and colour steps; the table itself
//! is restored through the project's `NetClassHistory` when the marker comes up.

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

    /// Whether the sheet at `path` has a step Ctrl+Z (`undoing`) or Ctrl+Y
    /// would move: an edit, or a pick that is still its project's newest
    /// class edit. Dead markers on the way are stepped over.
    pub(crate) fn sheet_has_step(&self, path: &std::path::Path, undoing: bool) -> bool {
        sheet_has_step(self, path, undoing)
    }

    /// Step the active sheet's timeline over the markers on top of it:
    /// apply the first live one, drop the dead ones on the way (their
    /// project history moved on, or the project closed). `true` when a pick
    /// was applied; `false` when an edit of the sheet, or nothing, is next.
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

    /// Revert (`undoing`) or re-apply the class-table step `marker` names.
    /// Only for a live marker (`DocumentState::net_class_pick_is_live`): its project
    /// is open and its history's next step is the one named.
    fn apply_pick(&mut self, marker: ClassPickMarker, undoing: bool) {
        let document = &mut self.document_state;
        let history = &mut document.net_class_history;
        let stepped: Vec<_> = document
            .projects
            .iter_mut()
            .filter(|p| p.id.raw() == marker.project)
            .map(|project| {
                let history = history.entry(project.id).or_default();
                let moved = if undoing {
                    history.undo(&mut project.data.net_classes)
                } else {
                    history.redo(&mut project.data.net_classes)
                };
                debug_assert!(moved, "a live marker names a step the history can take");
                project.id
            })
            .collect();
        for id in stepped {
            document.sync_project_history_dirty(id, false);
        }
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

fn sheet_has_step(app: &crate::app::Signex, path: &std::path::Path, undoing: bool) -> bool {
    let Some(engine) = app.document_state.engines.get(path) else {
        return false;
    };
    // A typed preview is the next undo, and it ends any redo branch.
    if engine.live_edit_drawing().is_some() {
        return undoing;
    }
    engine
        .steps_from_top(undoing)
        .any(|marker| marker.is_none_or(|m| app.document_state.net_class_pick_is_live(m, undoing)))
}

fn step_net_class_pick(app: &mut crate::app::Signex, undoing: bool) -> bool {
    let Some(path) = app.document_state.active_path.clone() else {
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
    let marker = (app.document_state.engines.get(path)?).next_class_pick(undoing)?;
    if !app.document_state.net_class_pick_is_live(marker, undoing) {
        return None;
    }
    let project = (app.document_state.projects.iter())
        .find(|p| p.id.raw() == marker.project)?
        .id;
    let kind = crate::app::document_lease::step_kind(undoing);
    app.refuse_if_project_leased(project, kind)
}

fn step_net_class_pick_on(
    app: &mut crate::app::Signex,
    path: &std::path::Path,
    undoing: bool,
) -> bool {
    while let Some(marker) = app
        .document_state
        .engines
        .get(path)
        .and_then(|engine| engine.next_class_pick(undoing))
    {
        let applied = app.document_state.net_class_pick_is_live(marker, undoing);
        // #4078: a live marker naming a step of a command's group moves the
        // whole group, this marker with it.
        if applied && let Some(group) = grouped_pick(app, marker, undoing) {
            return app.step_board_undo_group(group, undoing);
        }
        if applied {
            app.apply_pick(marker, undoing);
        }
        if let Some(engine) = app.document_state.engines.get_mut(path) {
            // A marker not applied is dead for good (see the engine).
            if applied {
                engine.pass_class_pick(undoing);
            } else {
                engine.pass_dead_class_pick(undoing);
            }
        }
        // A pass can push the saved step off a full stack.
        app.document_state.sync_history_dirty(path);
        if applied {
            app.refresh_panel_ctx();
            return true;
        }
    }
    false
}

/// The command group the class step a live `marker` names belongs to, if
/// a record holds it (#4078).
fn grouped_pick(
    app: &crate::app::Signex,
    marker: ClassPickMarker,
    undoing: bool,
) -> Option<signex_engine::UndoGroupId> {
    let project = (app.document_state.projects.iter()).find(|p| p.id.raw() == marker.project)?;
    app.grouped_class_step(project.id, undoing)
}

impl crate::app::state::DocumentState {
    /// Whether `marker` is still the step its project's class history would
    /// revert (`undoing`) or re-apply, in a project that is still open.
    pub(crate) fn net_class_pick_is_live(&self, marker: ClassPickMarker, undoing: bool) -> bool {
        let Some(project) = self.projects.iter().find(|p| p.id.raw() == marker.project) else {
            return false;
        };
        self.net_class_history
            .get(&project.id)
            .is_some_and(|history| {
                let top = if undoing {
                    history.top_undo_id()
                } else {
                    history.top_redo_id()
                };
                top == Some(marker.step)
            })
    }
}
