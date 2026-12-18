//! Bring to Front and Send to Back with nothing to move: the command is
//! reported as having had nothing to act on, not as run.

use signex_engine::ReorderDirection;
use signex_i18n::ids;

use super::CommandOutcome;
use crate::app::Signex;
use crate::keymap::AppCommandId;

/// Where `command` puts the selection, when it is a z-order command.
fn direction_of(command: &AppCommandId) -> Option<ReorderDirection> {
    match command.as_str() {
        "bring_to_front" | "move_to_front" => Some(ReorderDirection::ToFront),
        "send_to_back" => Some(ReorderDirection::ToBack),
        _ => None,
    }
}

impl Signex {
    /// `Disabled` for a z-order command whose selection is already in place:
    /// the engine would record no step, so the command did not run.
    pub(super) fn reorder_noop_outcome(&self, command: &AppCommandId) -> Option<CommandOutcome> {
        reorder_noop_outcome(self, command)
    }
}

fn reorder_noop_outcome(app: &Signex, command: &AppCommandId) -> Option<CommandOutcome> {
    let direction = direction_of(command)?;
    let selected = &app.interaction_state.active_canvas().selected;
    if selected.is_empty() {
        return None;
    }
    let engine = app.document_state.active_engine()?;
    (!engine.reorder_would_move(selected, direction)).then(|| CommandOutcome::Disabled {
        reason: ids::COMMAND_NEEDS_NOTHING_TO_REORDER.into(),
    })
}
