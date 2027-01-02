//! The right of a request whose command runs by way of its window message:
//! the message cannot carry it (`Message` is `Clone`, a right is not), so it
//! waits here for the length of the dispatch, and the handler that runs the
//! command from what is in view takes it ([`right_to_run`]). One request is
//! then one decision (docs/DECISIONS.md, 2026-12-11).

use signex_i18n::Translatable;

use super::admission_refusal;
use crate::app::Signex;
use crate::app::agent::peer_of;
use crate::app::command::CommandArgs;
use crate::app::core::ports::admission::RunRight;
use crate::keymap::AppCommandId;

/// Run `dispatch` with `right` at hand for the command's own handler. After
/// it `right` is gone, taken or not.
pub(crate) fn with_right<R>(
    app: &mut Signex,
    right: RunRight,
    dispatch: impl FnOnce(&mut Signex) -> R,
) -> R {
    let around = app.agent.handed_right.replace(right);
    let ran = dispatch(app);
    app.agent.handed_right = around;
    ran
}

/// The right to run `command` with `args` for the subject of the command
/// that runs now: the one its request handed over, once, or else one asked
/// for here. The refusal, when admission gives none.
pub(crate) fn right_to_run(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Result<RunRight, Translatable> {
    let subject = app.command_subject();
    let admission = &app.document_state.admission;
    let handed = app.agent.handed_right.take_if(|right| {
        *right.subject() == subject && admission.accept_run(right, command).is_ok()
    });
    if let Some(right) = handed {
        return Ok(right);
    }
    let peer = peer_of(&app.agent.origin);
    app.row_right((command, args), &subject, &peer)
        .map_err(|rule| admission_refusal(command, rule))
}
