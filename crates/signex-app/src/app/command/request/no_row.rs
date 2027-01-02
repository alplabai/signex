//! A request for a command without a catalog row: nothing may run it, so it
//! has no right, and each surface says there is no such command as it always
//! did. No bridge arm and no handler exists without a row (`bridge.rs`), so
//! the window's dispatch below runs nothing.

use iced::Task;

use super::{RequestOutcome, RequestSurface};
use crate::app::command::core_route::NOT_RUN;
use crate::app::command::{CommandArgs, CommandOutcome, Ran, refused};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The answer to `command` from `surface`.
pub(super) fn answer(
    app: &mut Signex,
    surface: RequestSurface,
    command: &AppCommandId,
    args: CommandArgs,
) -> (RequestOutcome, Task<Message>) {
    let (outcome, task) = match surface {
        // With its Command Log row.
        RequestSurface::Gui { window } => app.dispatch_command_reporting(command, args, window),
        RequestSurface::Headless => app.run_headless_request(command, args, None),
        RequestSurface::Agent(_) => refused(NOT_RUN),
    };
    (
        RequestOutcome::of(app.commands.catalog(), command.as_str(), outcome),
        task,
    )
}

/// The same on a headless run, under the origin that run set.
pub(crate) fn headless_answer(app: &mut Signex, command: &AppCommandId, args: CommandArgs) -> Ran {
    if args.has_operands() {
        return refused(NOT_RUN);
    }
    app.dispatch_command_reporting(command, args, None)
}

/// The same for a row of the Command Log run again.
pub(super) fn replay_refusal(app: &Signex, command: &AppCommandId) -> RequestOutcome {
    let catalog = app.commands.catalog();
    RequestOutcome::of(catalog, command.as_str(), CommandOutcome::UnknownId)
}
