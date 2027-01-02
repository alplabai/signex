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
        RequestSurface::Headless => app.answer_headless_without_row(command, args),
        RequestSurface::Agent(_) => refused(NOT_RUN),
    };
    (
        RequestOutcome::of(app.commands.catalog(), command.as_str(), outcome),
        task,
    )
}

/// The same on a headless run, past the check that it is one.
pub(crate) fn headless_answer(app: &mut Signex, command: &AppCommandId, args: CommandArgs) -> Ran {
    if args.has_operands() {
        return refused(NOT_RUN);
    }
    let origin = crate::app::agent::Origin::agent(Some(std::process::id()));
    app.with_origin(origin, |app| {
        app.dispatch_command_reporting(command, args, None)
    })
}

/// The same for a row of the Command Log run again.
pub(super) fn replay_refusal(app: &Signex, command: &AppCommandId) -> RequestOutcome {
    let catalog = app.commands.catalog();
    RequestOutcome::of(catalog, command.as_str(), CommandOutcome::UnknownId)
}
