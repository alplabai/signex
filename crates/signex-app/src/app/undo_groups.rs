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
use crate::app::state::StepLease;
use crate::app::state::document_kinds::{GroupMove, SteppedMembers, group_steppers};
use crate::app::state::undo_group_step::MixedGroupRefusal;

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
        let mut steppers = group_steppers().into_iter();
        if steppers.all(|stepper| stepper.members(&sheets).is_empty()) {
            self.undo_groups.remove(&group);
        } else {
            self.undo_groups.insert(group, sheets);
        }
    }
}

impl Signex {
    /// Allocate a group id for a project-wide step.
    pub(super) fn mint_undo_group(&mut self) -> signex_engine::UndoGroupId {
        self.document_state.mint_undo_group()
    }

    /// Record which sheets a group touched, once the run knows.
    pub(super) fn set_undo_group_sheets(
        &mut self,
        group: signex_engine::UndoGroupId,
        sheets: UndoGroupSheets,
    ) {
        self.document_state.record_undo_group(group, sheets);
    }

    /// Whether `group` holds steps of a board, or of anything else that has
    /// no grouped step of its own (#2366): those move through
    /// [`Self::step_board_undo_group`], not the sheets' grouped step.
    pub(super) fn undo_group_has_boards(&self, group: signex_engine::UndoGroupId) -> bool {
        let Some(recorded) = self.document_state.undo_groups.get(&group) else {
            return false;
        };
        (group_steppers().into_iter())
            .any(|stepper| !stepper.steps_alone() && !stepper.members(recorded).is_empty())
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
        let held = self.refuse_if_group_leased(group, undo).is_some();
        let step = GroupMove { group, undo };
        let plan = (self.document_state).plan_mixed_group(step, StepLease::of(!held));
        let plan = match plan {
            Ok(plan) => plan,
            Err(refusal) => {
                log_mixed_refusal(refusal, undo);
                return false;
            }
        };
        let mut all = SteppedMembers::default();
        for (stepper, members) in plan.members {
            let stepped = stepper.step(self, &members, step);
            all.moved.extend(stepped.moved);
            all.in_view = all.in_view.or(stepped.in_view);
        }
        (self.document_state).finish_mixed_group(group, undo, all.moved);
        as_step_events(self, |app| {
            app.finish_schematic_mutation(all.in_view, None, true, true);
        });
        self.refresh_panel_ctx();
        true
    }
}

/// Step the `sheets` of a mixed group, and repaint those not in view.
pub(crate) fn step_group_sheets(
    app: &mut Signex,
    sheets: &[std::path::PathBuf],
    step: GroupMove,
) -> SteppedMembers {
    let in_view = app.document_state.active_path.clone();
    let steps = (app.document_state).step_mixed_sheets(in_view.as_deref(), sheets, step);
    for error in steps.errors {
        crate::diagnostics::log_error("Engine group step failed", &anyhow::Error::new(error));
    }
    if !steps.moved.is_empty() {
        // Undo/redo can bring back an older embedded library symbol.
        app.library.drift.check_pending = true;
    }
    as_step_events(app, |app| {
        for (path, patch) in &steps.members {
            app.repaint_member_sheet(path, *patch);
        }
    });
    SteppedMembers {
        moved: steps.moved,
        in_view: steps.active,
    }
}

/// Step the `boards` of a mixed group. One that takes no step stays.
pub(crate) fn step_group_boards(
    app: &mut Signex,
    boards: &[std::path::PathBuf],
    step: GroupMove,
) -> SteppedMembers {
    let mut stepped = SteppedMembers::default();
    for path in boards {
        if step_board_run(app, path, step.group, step.undo) {
            stepped.moved.push(path.clone());
        }
    }
    stepped
}

/// The Messages line of a mixed group's refused undo (`undo`) or redo.
fn log_mixed_refusal(refusal: MixedGroupRefusal, undo: bool) {
    match refusal {
        MixedGroupRefusal::Blocked { noun, files } => {
            let verb = if undo { "undo" } else { "redo" };
            crate::diagnostics::log_warning(format!(
                "Cannot {verb} the {noun}: {} has a later step. Undo the newer edit there first.",
                file_names(&files),
            ));
        }
        MixedGroupRefusal::OutOfReach(line) => {
            crate::diagnostics::log_warning(line.render_en_us());
        }
        // The lease hook's own line is in Messages.
        MixedGroupRefusal::Held | MixedGroupRefusal::NothingToStep => {}
    }
}

/// Undo (`undo`) or redo every step of `group` on top of the board at `path`
/// (#4146): a command that made several board steps moves as one. Whether any
/// moved.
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
