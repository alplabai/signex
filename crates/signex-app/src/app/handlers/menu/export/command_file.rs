//! A file a command writes from its operands (#2470): the write runs off the
//! UI thread as the command's, never under the grant of a picked file, and
//! the command is answered once it landed, or refused with the reason. An
//! agent or a script is never told a file was written that was not.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::Value;
use signex_i18n::Translatable;

use super::write::{CommandTarget, WriteRule};
use crate::app::agent::WaitingCommand;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::contracts::ExportWriteOutcome;
use crate::app::notebook_project::because;
use crate::app::{ExportMsg, Message, Signex};
use crate::keymap::AppCommandId;

/// The answer a command's export owes until its file is written.
#[derive(Debug, Clone, PartialEq)]
pub struct OwedExport {
    waiting: WaitingCommand,
    /// The document the command named.
    document: PathBuf,
    answer: Value,
}

impl OwedExport {
    /// The command that asked for the export.
    pub(crate) fn waiting(&self) -> &WaitingCommand {
        &self.waiting
    }

    /// The answer with `value` under `name`, for what is known only once the
    /// file is made.
    pub(crate) fn answering(mut self, name: &str, value: Value) -> Self {
        self.answer[name] = value;
        self
    }

    /// The message that settles this answer with `outcome`.
    pub(super) fn settled(self, outcome: ExportWriteOutcome) -> Message {
        let owed = self;
        Message::Export(ExportMsg::CommandWritten(Box::new(CommandWritten {
            owed,
            outcome,
        })))
    }
}

/// What [`ExportMsg::CommandWritten`] carries: the owed answer and what the
/// write came to.
#[derive(Debug, Clone)]
pub struct CommandWritten {
    owed: OwedExport,
    outcome: ExportWriteOutcome,
}

/// A command's made file and where it goes.
pub(crate) struct CommandFile {
    pub(crate) what: &'static str,
    pub(crate) path: PathBuf,
    pub(crate) rule: WriteRule,
    pub(crate) bytes: Vec<u8>,
    pub(crate) success_log: String,
    pub(crate) warnings: Vec<String>,
}

/// A command's made file, whose target was decided before.
pub(crate) struct MadeFile {
    pub(crate) what: &'static str,
    pub(crate) bytes: Vec<u8>,
    pub(crate) success_log: String,
    pub(crate) warnings: Vec<String>,
}

/// `task` with its write's outcome settling `owed`.
pub(super) fn settling(task: Task<Message>, owed: OwedExport) -> Task<Message> {
    task.map(move |message| match message {
        Message::Export(ExportMsg::FileWritten(outcome)) => owed.clone().settled(*outcome),
        other => other,
    })
}

fn owe_export(
    app: &mut Signex,
    id: &'static str,
    args: &CommandArgs,
    document: &Path,
    answer: Value,
) -> (OwedExport, CommandOutcome) {
    let command = AppCommandId::new(id).expect("a catalog id is valid");
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let owed = OwedExport {
        waiting,
        document: document.to_path_buf(),
        answer,
    };
    (owed, CommandOutcome::Deferred { ticket })
}

fn write_owed_export(app: &mut Signex, owed: OwedExport, file: CommandFile) -> Task<Message> {
    let task = app.write_command_export(&owed.waiting, file);
    settling(task, owed)
}

fn write_owed_to(
    app: &mut Signex,
    owed: OwedExport,
    target: CommandTarget,
    made: MadeFile,
) -> Task<Message> {
    let target = target.held(app);
    settling(app.write_to_command_target(target, made), owed)
}

fn refuse_owed_export(app: &mut Signex, owed: OwedExport, reason: Translatable) -> Task<Message> {
    let OwedExport {
        waiting, document, ..
    } = owed;
    app.finish_completed_command(waiting, &document, move |_| CommandOutcome::Disabled {
        reason,
    })
}

impl Signex {
    /// Defer the command `id` until its export of `document` is written:
    /// what is owed, and the outcome to return now.
    pub(crate) fn owe_export(
        &mut self,
        id: &'static str,
        args: &CommandArgs,
        document: &Path,
        answer: Value,
    ) -> (OwedExport, CommandOutcome) {
        owe_export(self, id, args, document, answer)
    }

    /// Write `file` off the UI thread, then settle `owed`. The caller has
    /// checked its folder is not being renamed (`refuse_while_project_moves`).
    pub(crate) fn write_owed_export(
        &mut self,
        owed: OwedExport,
        file: CommandFile,
    ) -> Task<Message> {
        write_owed_export(self, owed, file)
    }

    /// [`Self::write_owed_export`] of `made` to the `target` decided when
    /// the command started.
    pub(crate) fn write_owed_to(
        &mut self,
        owed: OwedExport,
        target: CommandTarget,
        made: MadeFile,
    ) -> Task<Message> {
        write_owed_to(self, owed, target, made)
    }

    /// The export ended without a file: refuse its command for `reason`.
    pub(crate) fn refuse_owed_export(
        &mut self,
        owed: OwedExport,
        reason: Translatable,
    ) -> Task<Message> {
        refuse_owed_export(self, owed, reason)
    }

    /// A command's file was written, or not: the export's Messages lines,
    /// then the command answered or refused. A written file is reported also
    /// after the agent session ended (#3814).
    pub(crate) fn finish_command_export(&mut self, written: CommandWritten) -> Task<Message> {
        let CommandWritten { owed, outcome } = written;
        let result = outcome.result.clone();
        let logged = self.handle_export_written(outcome);
        let answered = match result {
            Ok(()) => {
                let OwedExport {
                    waiting,
                    document,
                    answer,
                } = owed;
                self.finish_written_command(waiting, &document, move |_| {
                    CommandOutcome::Answered(answer)
                })
            }
            Err(why) => self.refuse_owed_export(owed, because(why)),
        };
        Task::batch([logged, answered])
    }
}
