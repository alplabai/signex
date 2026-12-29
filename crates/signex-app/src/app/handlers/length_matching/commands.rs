//! `length_matching` with its operand (#2797): the answer is the core's
//! (`state/queries/length_groups.rs`). Without operands the same id opens the
//! tab, so it is no query of the core's table. `set_length_group` and
//! `remove_length_group` plan in the core (`state/commands/length_groups.rs`).

use iced::Task;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::pcb_tune::outcome;
use crate::app::state::queries;
use crate::app::{Message, Signex};

/// `length_matching document=<board>`: every group with its members'
/// routed lengths against the band.
pub(crate) fn length_matching(
    app: &mut Signex,
    args: &CommandArgs,
) -> (CommandOutcome, Task<Message>) {
    let call = app.call_context(());
    outcome(queries::length_matching(
        &app.document_state,
        &call,
        args.operand_values(),
    ))
}
