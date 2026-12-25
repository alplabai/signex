//! A symbol or footprint save an agent asks for over the socket (or through
//! `signex-cli run --attach`) is answered once the write has settled, not
//! when it starts (#4035): a refused or failed write answers with its reason
//! instead of `ran`. A headless run already waits for the save's task and
//! fails its line on the notice, so it keeps that path. See
//! `docs/AGENT_SOCKET.md`, "Known limits".

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, UserText, ids};

use super::{AgentMsg, WaitingCommand};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{FileMsg, Message, Signex};
use crate::keymap::AppCommandId;
use crate::persist::{PrimitiveSaveDone, PrimitiveSaveOutcome};

/// The write of a save a socket request waits on settled: `failure` is why
/// nothing was written, `None` when the file was written.
#[derive(Debug, Clone)]
pub struct SaveSettled {
    pub(crate) waiting: WaitingCommand,
    pub(crate) document: PathBuf,
    pub(crate) failure: Option<Translatable>,
}

impl Signex {
    /// `task`, the started write of the symbol or footprint at `path`, as
    /// the request's answer: for an agent's request over the socket,
    /// deferred and answered on its ticket once the write lands. A person's
    /// save, a headless run's (which waits for the task itself) and a save
    /// queued behind a running write (no task of its own) answer `Ran` now.
    pub(crate) fn answer_primitive_save_when_settled(
        &mut self,
        args: &CommandArgs,
        path: &Path,
        task: Task<Message>,
    ) -> (CommandOutcome, Task<Message>) {
        answer_primitive_save_when_settled(self, args, path, task)
    }

    /// The write a socket request waited on settled: answer it.
    pub(crate) fn handle_save_settled(&mut self, settled: SaveSettled) -> Task<Message> {
        handle_save_settled(self, settled)
    }
}

fn answer_primitive_save_when_settled(
    app: &mut Signex,
    args: &CommandArgs,
    path: &Path,
    task: Task<Message>,
) -> (CommandOutcome, Task<Message>) {
    if app.headless_answers().is_some() || task.units() == 0 {
        return (CommandOutcome::Ran, task);
    }
    let Ok(command) = AppCommandId::new("save_document") else {
        return (CommandOutcome::Ran, task);
    };
    // The waiting request carries the origin it was asked under, so this
    // reads no ambient origin of its own (ADR-0008 D3).
    let waiting = app.wait_for_command(&command, args);
    if !waiting.origin.is_agent() {
        return (CommandOutcome::Ran, task);
    }
    let ticket = waiting.ticket;
    let task = settled_on_primitive_save(task, waiting, path.to_path_buf());
    (CommandOutcome::Deferred { ticket }, task)
}

/// `task` with the waiting request answered once the write of `document` in
/// it lands. The write's own message still runs first, for the editor's dirty
/// flag, Messages and the Save Failed or conflict card.
fn settled_on_primitive_save(
    task: Task<Message>,
    waiting: WaitingCommand,
    document: PathBuf,
) -> Task<Message> {
    task.then(move |message| {
        let failure = match &message {
            Message::File(FileMsg::PrimitiveSaved(done)) if done.path == document => {
                Some(failure_of(done))
            }
            _ => None,
        };
        let Some(failure) = failure else {
            return Task::done(message);
        };
        let settled = SaveSettled {
            waiting: waiting.clone(),
            document: document.clone(),
            failure,
        };
        let settled = Message::Agent(AgentMsg::SaveSettled(Box::new(settled)));
        Task::batch([Task::done(message), Task::done(settled)])
    })
}

/// Why the write in `done` left the file as it was, `None` when it wrote.
fn failure_of(done: &PrimitiveSaveDone) -> Option<Translatable> {
    match &done.result {
        Ok(PrimitiveSaveOutcome::Written(_)) => None,
        Ok(PrimitiveSaveOutcome::SamePrimitiveChanged(conflict)) => {
            let name = done.path.file_name().map_or_else(
                || done.path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            Some(
                Translatable::new(ids::NOTICE_DISK_CHANGED_PRIMITIVE)
                    .arg("primitives", conflict.names().join(", "))
                    .arg("name", name),
            )
        }
        Err(reason) => Some(Translatable::verbatim(UserText::new(reason.clone()))),
    }
}

fn handle_save_settled(app: &mut Signex, settled: SaveSettled) -> Task<Message> {
    let SaveSettled {
        waiting,
        document,
        failure,
    } = settled;
    // The write already happened (or did not) off the UI thread: the answer
    // reports it whatever the gate says now.
    app.finish_written_command(waiting, &document, move |_| match failure {
        None => CommandOutcome::Ran,
        Some(reason) => CommandOutcome::Disabled { reason },
    })
}
