//! `open_document`, `new_document` and `new_pcb_document` answer with the
//! document they made (#2172, #2470). A headless run goes to completion inside the dispatch: the open or
//! the project creation is a chain of background tasks, run here to their end,
//! and the answer is the document that appeared: its id, path and kind. A GUI
//! caller is unchanged: it never reaches this.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::json;
use signex_i18n::{Translatable, ids};

use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The commands that make a document and so answer with it.
pub(crate) fn answers_with_the_new_document(command: &AppCommandId) -> bool {
    matches!(
        command.as_str(),
        "open_document" | "new_document" | "new_project_with_profile" | "new_pcb_document"
    )
}

/// What was asked for and what existed before the command ran.
pub(crate) struct OpenSnapshot {
    asked: Option<PathBuf>,
    before: HashSet<Option<PathBuf>>,
    /// The documents held then: a project can name a board not made yet,
    /// which is listed but not held until New PCB makes it (#2470).
    held_before: HashSet<Option<PathBuf>>,
}

impl OpenSnapshot {
    /// Why a command client's `command` is refused before anything runs:
    /// `open_document` of a `.snxlib` would open a Library Browser, not a
    /// document (#4062). A person's File ▸ Open never reaches this.
    pub(crate) fn refused_up_front(&self, command: &AppCommandId) -> Option<CommandOutcome> {
        if command.as_str() != "open_document" {
            return None;
        }
        let reason = library_open_refusal(self.asked.as_deref()?)?;
        Some(CommandOutcome::Disabled { reason })
    }
}

/// Why a command client's `open_document` of `path` is refused by the kind
/// of file it names, the same for a headless run and the command socket
/// (#4062): a `.snxlib` is a library, not a document. Only the name is
/// read, so the answer says nothing about whether the file exists.
pub(crate) fn library_open_refusal(path: &Path) -> Option<Translatable> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("snxlib"))
        .then(|| Translatable::new(ids::LIBRARY_COMMAND_OPEN_NOT_A_DOCUMENT))
}

impl Signex {
    /// Taken before the command is dispatched: the `path` operand, else the
    /// dialog's `path` answer, and the documents that already exist. Arms
    /// the refusal slot for that path (#4064).
    pub(crate) fn open_snapshot(&mut self, args: &CommandArgs) -> OpenSnapshot {
        open_snapshot(self, args)
    }

    /// A failure reporter's note that opening or creating `path` failed for
    /// `reason`: kept for the command's answer only while a command request
    /// armed the slot for that path (#4064).
    pub(crate) fn note_command_refusal(&mut self, path: &Path, reason: &str) {
        note_command_refusal(self, path, reason)
    }

    /// Disarm the refusal slot, as every way out of a command request does.
    pub(crate) fn clear_command_refusal(&mut self) {
        clear_command_refusal(self)
    }

    /// What a headless dispatch of `command` answers when it ran `task`: the
    /// task is driven to its end first. The document is the one at the dialog's
    /// `path` answer, else the project that was just created.
    pub(crate) fn settle_and_answer_new_document(
        &mut self,
        command: &AppCommandId,
        snapshot: OpenSnapshot,
        task: Task<Message>,
    ) -> (CommandOutcome, Task<Message>) {
        settle_and_answer_new_document(self, command, snapshot, task)
    }
}

fn open_snapshot(app: &mut Signex, args: &CommandArgs) -> OpenSnapshot {
    let snapshot = snapshot_of(app, args);
    app.document_state
        .arm_command_refusal(snapshot.asked.clone());
    snapshot
}

fn note_command_refusal(app: &mut Signex, path: &Path, reason: &str) {
    let armed_here = app
        .document_state
        .command_refusal
        .armed_path()
        .is_some_and(|armed| armed == path || app.is_same_document_file(path, armed));
    if armed_here {
        app.document_state.fill_command_refusal(reason);
    }
}

fn clear_command_refusal(app: &mut Signex) {
    app.document_state.take_command_refusal();
}

fn snapshot_of(app: &Signex, args: &CommandArgs) -> OpenSnapshot {
    let operand = match args.operand("path") {
        Some(OperandValue::Path(path)) => Some(path.clone()),
        _ => None,
    };
    let entries = app.document_entries();
    OpenSnapshot {
        asked: operand
            .or_else(|| app.headless_answers().and_then(|a| a.peek("path")))
            .map(PathBuf::from),
        held_before: entries
            .iter()
            .filter(|entry| entry.loaded)
            .map(|entry| entry.path.clone())
            .collect(),
        before: entries.into_iter().map(|entry| entry.path).collect(),
    }
}

fn settle_and_answer_new_document(
    app: &mut Signex,
    command: &AppCommandId,
    snapshot: OpenSnapshot,
    task: Task<Message>,
) -> (CommandOutcome, Task<Message>) {
    let OpenSnapshot {
        asked,
        before,
        held_before,
    } = snapshot;
    let settled = crate::task_driver::TaskDriver::new().settle(app, task);
    let refusal = app.document_state.take_command_refusal();
    if let Err(error) = settled {
        return (
            CommandOutcome::disabled(format!("`{}` did not finish: {error}", command.as_str())),
            Task::none(),
        );
    }
    app.reconcile_document_ids();
    let entries = app.document_entries();
    let at_asked = |entry: &&DocumentEntry| {
        asked
            .as_deref()
            .zip(entry.path.as_deref())
            .is_some_and(|(want, got)| app.is_same_document_file(got, want))
    };
    let created = |entry: &&DocumentEntry| {
        entry.kind == DocumentKind::Project && !before.contains(&entry.path)
    };
    let new_board = |entry: &&DocumentEntry| {
        entry.kind == DocumentKind::Pcb && entry.loaded && !held_before.contains(&entry.path)
    };
    let found = match command.as_str() {
        "open_document" => entries.iter().find(at_asked),
        "new_pcb_document" => entries.iter().find(new_board),
        _ => entries.iter().find(created),
    };
    let outcome = match found.and_then(|entry| Some((entry, entry.id?))) {
        Some((entry, id)) => CommandOutcome::Answered(json!({
            "id": id.to_string(),
            "path": entry.path.as_ref().map(|p| p.display().to_string()),
            "kind": entry.kind.as_str(),
        })),
        // The reason the chain gave for this request; a failure that gave
        // none says so (#4064).
        None => CommandOutcome::disabled(match refusal {
            Some(reason) => format!("`{}` made no document: {reason}", command.as_str()),
            None => format!(
                "`{}` made no document and its open or create gave no reason",
                command.as_str()
            ),
        }),
    };
    (outcome, Task::none())
}
