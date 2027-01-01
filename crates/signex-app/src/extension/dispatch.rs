//! An extension's catalog command on the shared dispatch path: every surface
//! (keymap, palette, menu, a headless run) reaches it through
//! `Signex::dispatch_command_reporting`, which hands an `ext.` id here.

use iced::Task;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// Run the installed extension command `command`: its handler, then its
    /// owner's `update` with the message the handler made. `None` for an id
    /// the app's registry does not route to an extension's command: one no
    /// installed extension added, which takes the path of any id the catalog
    /// does not have, or an extension's query, which is asked as every query.
    pub(crate) fn dispatch_extension_command(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Option<(CommandOutcome, Task<Message>)> {
        let handled = self
            .commands
            .outside_command(command.as_str())?
            .handle(args);
        // The message carries who ran the command, so what the extension
        // does with it later keeps that requester's permissions (#4045).
        let requester = super::requester::of_command(self, command);
        Some(match handled {
            Ok(message) => (
                CommandOutcome::Ran,
                self.dispatch_update(Message::Extension(message.with_requester(requester))),
            ),
            Err(reason) => (CommandOutcome::Disabled { reason }, Task::none()),
        })
    }
}
