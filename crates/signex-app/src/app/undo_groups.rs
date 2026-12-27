//! Project-wide undo steps: one history entry per sheet, stamped with a shared
//! [`signex_engine::UndoGroupId`], undone and redone together.
//!
//! An annotate run under "Annotate undo: One step for the whole project"
//! stamps each touched sheet's entry with one group. Ctrl+Z / Ctrl+Y on any of
//! those sheets then moves every live sheet of the group in one step.
//!
//! Out-of-order rule: a grouped step moves only when every live sheet of the
//! group has the group's entry on top of the relevant stack. A sheet edited
//! after the run has a newer entry on top, so undoing the group would revert
//! the run underneath that edit; the step is refused instead, with a Messages
//! panel line naming the sheets, and nothing changes. Undo that newer edit
//! first. For redo, a sheet the undo did not revert owes nothing; one that has
//! the group deeper in its undo stack but not on its redo stack (edited after
//! the undo) refuses.
//!
//! Undo until you save (#2760): a member no engine holds (saved and closed) or
//! whose history no longer holds the run (reopened, or trimmed past the history
//! cap) refuses the whole step, in both directions, before any sheet moves.
//! One Messages line names those sheets; a project is never left half undone.

use super::*;

use signex_i18n::RenderTranslatable;

use crate::app::agent::as_step_events;
use crate::app::core::undo_groups::file_names;
pub use crate::app::core::undo_groups::{UndoGroupKind, UndoGroupSheets};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StepDirection {
    Undo,
    Redo,
}

impl StepDirection {
    pub(super) fn top(self, engine: &signex_engine::Engine) -> Option<signex_engine::UndoGroupId> {
        match self {
            StepDirection::Undo => engine.next_undo_group(),
            StepDirection::Redo => engine.next_redo_group(),
        }
    }
}

impl crate::app::state::DocumentState {
    /// Record which sheets a group touched; a group that touched none goes.
    pub(crate) fn record_undo_group(
        &mut self,
        group: signex_engine::UndoGroupId,
        sheets: UndoGroupSheets,
    ) {
        if sheets.live.is_empty() && sheets.boards.is_empty() {
            self.undo_groups.remove(&group);
        } else {
            self.undo_groups.insert(group, sheets);
        }
    }
}

impl Signex {
    /// Allocate a group id for a project-wide step.
    pub(super) fn mint_undo_group(&mut self) -> signex_engine::UndoGroupId {
        let id = signex_engine::UndoGroupId::new(self.document_state.next_undo_group);
        self.document_state.next_undo_group += 1;
        id
    }

    /// Record which sheets a group touched, once the run knows.
    pub(super) fn set_undo_group_sheets(
        &mut self,
        group: signex_engine::UndoGroupId,
        sheets: UndoGroupSheets,
    ) {
        self.document_state.record_undo_group(group, sheets);
    }

    /// Whether `group` holds board steps (#2366): those move through
    /// [`Self::step_board_undo_group`], not the sheets' grouped step.
    pub(super) fn undo_group_has_boards(&self, group: signex_engine::UndoGroupId) -> bool {
        (self.document_state.undo_groups.get(&group))
            .is_some_and(|sheets| !sheets.boards.is_empty())
    }

    /// Project a grouped step of the sheets: its notices and the other
    /// members' windows, then the active canvas. The panel context follows
    /// any step that ran, so the ERC panel's out-of-date notice does even
    /// when the active sheet itself was not touched. Returns the step's
    /// `stepped`.
    pub(super) fn project_group_step(
        &mut self,
        step: crate::app::state::sheet_change::GroupStep,
        update_selection_info: bool,
    ) -> bool {
        use crate::app::projector::RefreshScope;
        self.project_events(step.members, RefreshScope::Member);
        let scope = RefreshScope::ActiveCanvas {
            clear_overlay: true,
            update_selection_info,
        };
        self.project_events(step.active, scope);
        if step.ran {
            self.refresh_panel_ctx();
        }
        step.stepped
    }

    /// Undo (`undo`) or redo a group that holds board steps as well as sheet
    /// steps (#2366), from the board or from a sheet: every live member moves
    /// in one step. Refused, with nothing moved, when a member has a later
    /// step above the group's, or a member is out of reach (#2760).
    pub(crate) fn step_board_undo_group(
        &mut self,
        group: signex_engine::UndoGroupId,
        undo: bool,
    ) -> bool {
        if self.refuse_if_group_leased(group, undo).is_some() {
            return false;
        }
        let Some(recorded) = self.document_state.undo_groups.get(&group).cloned() else {
            return false;
        };
        let direction = if undo {
            StepDirection::Undo
        } else {
            StepDirection::Redo
        };
        let owed = |path: &std::path::PathBuf| undo || recorded.undone.contains(path);
        let (mut sheets, mut boards, mut blocked, mut skipped) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        // #4146: a member holds the group as one run of steps on top, all
        // of which move; a later step between them blocks like one on top.
        let split = |top: usize, all: usize| undo && top < all;
        for path in &recorded.live {
            match self.document_state.engines.get(path) {
                Some(engine)
                    if direction.top(engine) == Some(group)
                        && !split(
                            engine.undo_group_top_len(group),
                            engine.undo_group_len(group),
                        ) =>
                {
                    sheets.push(path.clone())
                }
                // A redo with no history at all: reopened, not edited.
                Some(engine)
                    if (undo && engine.has_undo_group(group))
                        || (!undo && owed(path) && (engine.can_undo() || engine.can_redo())) =>
                {
                    blocked.push(path.clone());
                }
                _ if owed(path) => skipped.push(path.clone()),
                _ => {}
            }
        }
        for path in &recorded.boards {
            let Some(engine) = self.document_state.board_engine(path) else {
                if owed(path) {
                    skipped.push(path.clone());
                }
                continue;
            };
            let top = if undo {
                engine.next_undo_group()
            } else {
                engine.next_redo_group()
            };
            let whole = !split(
                engine.undo_group_top_len(group),
                engine.undo_group_len(group),
            );
            if top == Some(group) && whole {
                boards.push(path.clone());
            } else if (undo && engine.has_undo_group(group)) || (!undo && owed(path)) {
                blocked.push(path.clone());
            } else if owed(path) {
                skipped.push(path.clone());
            }
        }
        let verb = if undo { "undo" } else { "redo" };
        if !blocked.is_empty() {
            crate::diagnostics::log_warning(format!(
                "Cannot {verb} the {}: {} has a later step. Undo the newer edit there first.",
                recorded.noun(),
                file_names(&blocked),
            ));
            return false;
        }
        if !skipped.is_empty() {
            let line = recorded.out_of_reach(undo, &skipped);
            crate::diagnostics::log_warning(line.render_en_us());
            return false;
        }
        if sheets.is_empty() && boards.is_empty() {
            return false;
        }
        let active = self.document_state.active_path.clone();
        let mut active_patch = None;
        let mut moved = Vec::new();
        for path in &sheets {
            let Some(engine) = self.document_state.engines.get_mut(path) else {
                continue;
            };
            match step_sheet_run(engine, group, direction) {
                Ok(Some(patch)) => {
                    moved.push(path.clone());
                    // Undo/redo can bring back an older embedded library symbol.
                    self.library.drift.check_pending = true;
                    if active.as_ref() == Some(path) {
                        active_patch = Some(patch);
                    } else {
                        self.document_state.sync_history_dirty(path);
                        as_step_events(self, |app| app.repaint_member_sheet(path, patch));
                    }
                }
                Ok(None) => {}
                Err(error) => crate::diagnostics::log_error(
                    "Engine group step failed",
                    &anyhow::Error::new(error),
                ),
            }
        }
        for path in &boards {
            if self.step_board_run(path, group, undo) {
                moved.push(path.clone());
            }
        }
        if undo && let Some(record) = self.document_state.undo_groups.get_mut(&group) {
            record.undone = moved;
        }
        self.document_state.note_sheet_edit();
        as_step_events(self, |app| {
            app.finish_schematic_mutation(active_patch, None, true, true);
        });
        self.refresh_panel_ctx();
        true
    }

    /// Undo (`undo`) or redo every step of `group` on top of the board at
    /// `path` (#4146): a command that made several board steps moves as one.
    /// Whether any moved.
    fn step_board_run(
        &mut self,
        path: &std::path::Path,
        group: signex_engine::UndoGroupId,
        undo: bool,
    ) -> bool {
        step_board_run(self, path, group, undo)
    }
}

fn step_board_run(
    app: &mut Signex,
    path: &std::path::Path,
    group: signex_engine::UndoGroupId,
    undo: bool,
) -> bool {
    let mut moved = false;
    loop {
        let top = app.document_state.board_engine(path).and_then(|engine| {
            if undo {
                engine.next_undo_group()
            } else {
                engine.next_redo_group()
            }
        });
        if top != Some(group) || !app.step_board_once(path, undo) {
            return moved;
        }
        moved = true;
    }
}

/// Undo or redo every entry of `group` on top of `engine`'s stack in
/// `direction` (#4146): the patches of all of them, `None` when none moved.
pub(super) fn step_sheet_run(
    engine: &mut signex_engine::Engine,
    group: signex_engine::UndoGroupId,
    direction: StepDirection,
) -> Result<Option<signex_engine::DocumentPatch>, signex_engine::EngineError> {
    let mut patch: Option<signex_engine::DocumentPatch> = None;
    while direction.top(engine) == Some(group) {
        let stepped = match direction {
            StepDirection::Undo => engine.undo()?,
            StepDirection::Redo => engine.redo()?,
        };
        let Some(pair) = stepped else {
            break;
        };
        patch = Some(patch.map_or(pair.document, |sum| sum | pair.document));
    }
    Ok(patch)
}
