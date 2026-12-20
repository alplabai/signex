//! The answers owed a DRC check (#4114; ADR-0006, "What is not an effect"):
//! a route command, a via, or a footprint move that dragged copper lands at
//! once, and its command is answered once the check of its copper lands off
//! the UI thread (`command::copper_findings`). The board's revision is taken
//! as the check starts. A board that is closed or changed (an undo, another
//! edit) by the time the check lands answers `"drc": null` with the reason in
//! `drc_reason`, never the findings of another board, and the check is not
//! run again (ADR-0003 D1-D5; docs/DECISIONS.md, 2026-12-20). A save does not
//! change the revision. Every ticket is answered once: the socket request,
//! or the headless run that waits on it.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::Value;

use super::deferred::{Waited, WaitingCommand};
use super::{ChangeSnapshot, MessageLine, RequestMessages};
use crate::app::command::{
    CheckedAnswer, CommandArgs, CommandOutcome, CopperChecked, answer_landed_check,
    answer_stale_check,
};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// Why a check that landed lists nothing: its board's tab closed.
pub(crate) const BOARD_CLOSED: &str = "the board was closed before the check finished";

/// Why a check that landed lists nothing: its board changed meanwhile.
pub(crate) const BOARD_CHANGED: &str = "the board changed before the check finished";

/// Where the answer to an edit that owes a check starts from: the Messages
/// lines it logs while it runs and the documents' revisions before it ran.
pub(crate) struct CopperCheckOwner {
    caught: RequestMessages,
    before: ChangeSnapshot,
}

/// What the answer waiting for a check holds once the edit landed: the
/// command run with `args` on `board`, the answer so far, and what the check
/// adds to it.
pub(crate) struct CheckedEdit<'a> {
    pub(crate) command: &'a AppCommandId,
    pub(crate) args: &'a CommandArgs,
    pub(crate) board: &'a Path,
    pub(crate) answer: Value,
    pub(crate) shape: CheckedAnswer,
}

/// An edit's answer that waits for its check.
pub(crate) struct OwedCopperCheck {
    waiting: WaitingCommand,
    board: PathBuf,
    /// The board's revision once the edit landed (`pcb_revisions`).
    revision: Option<u64>,
    answer: Value,
    shape: CheckedAnswer,
    /// The Messages lines the edit logged, for its reply.
    said: Vec<MessageLine>,
    before: ChangeSnapshot,
}

impl Signex {
    /// The reply's starting point for an edit about to run.
    pub(crate) fn copper_check_owner(&self) -> CopperCheckOwner {
        copper_check_owner(self)
    }

    /// The edit landed and its answer waits for a check: a new ticket, in
    /// flight until the check lands.
    pub(crate) fn owe_copper_check(
        &mut self,
        edit: CheckedEdit<'_>,
        owner: CopperCheckOwner,
    ) -> u64 {
        owe_copper_check(self, edit, owner)
    }

    /// Whether the command waiting on `ticket` landed its edit and waits
    /// only for its check.
    pub(crate) fn owes_copper_check(&self, ticket: u64) -> bool {
        owes_copper_check(self, ticket)
    }

    /// The check of the answer waiting on its ticket landed: one fewer in
    /// flight, and its caller answered.
    pub(crate) fn copper_check_landed(&mut self, checked: &CopperChecked) -> Task<Message> {
        copper_check_landed(self, checked)
    }
}

fn copper_check_owner(app: &Signex) -> CopperCheckOwner {
    CopperCheckOwner {
        caught: RequestMessages::begin(),
        before: app.change_snapshot(),
    }
}

fn owes_copper_check(app: &Signex, ticket: u64) -> bool {
    app.agent.owed_copper.contains_key(&ticket)
}

fn owe_copper_check(app: &mut Signex, edit: CheckedEdit<'_>, owner: CopperCheckOwner) -> u64 {
    let waiting = app.wait_for_command(edit.command, edit.args);
    app.document_state.agent_edits.in_flight += 1;
    let ticket = waiting.ticket;
    let revision = app.document_state.pcb_revisions.get(edit.board).copied();
    let owed = OwedCopperCheck {
        waiting,
        board: edit.board.to_path_buf(),
        revision,
        answer: edit.answer,
        shape: edit.shape,
        said: owner.caught.finish(),
        before: owner.before,
    };
    app.agent.owed_copper.insert(ticket, owed);
    ticket
}

fn copper_check_landed(app: &mut Signex, checked: &CopperChecked) -> Task<Message> {
    app.document_state.agent_edit_landed();
    let Some(owed) = app.agent.owed_copper.remove(&checked.ticket) else {
        tracing::warn!(ticket = checked.ticket, "a check landed that no answer waits for");
        return Task::none();
    };
    let OwedCopperCheck {
        waiting,
        board,
        revision,
        mut answer,
        shape,
        said,
        before,
    } = owed;
    let caught = RequestMessages::after(said);
    match stale_reason(app, &board, revision) {
        Some(why) => answer_stale_check(&mut answer, &shape, why),
        None => answer_landed_check(&mut answer, &shape, &checked.found),
    }
    let outcome = Waited::Ran(CommandOutcome::Answered(answer));
    let id = waiting.command.as_str();
    app.answer_waiting(waiting.ticket, id, caught, &before, outcome);
    Task::none()
}

/// Why the check of the board at `path`, taken at `revision`, no longer
/// says anything of it: its tab closed, or it changed.
fn stale_reason(app: &Signex, path: &Path, revision: Option<u64>) -> Option<&'static str> {
    let docs = &app.document_state;
    if !docs.has_pcb_tab(path) {
        return Some(BOARD_CLOSED);
    }
    (docs.pcb_revisions.get(path).copied() != revision).then_some(BOARD_CHANGED)
}
