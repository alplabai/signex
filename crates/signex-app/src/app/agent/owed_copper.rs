//! The answers owed a DRC check (#4114; ADR-0006, "What is not an effect"):
//! a route command, a via, or a footprint move that dragged copper lands at
//! once, and its command is answered once the check of its copper lands off
//! the UI thread (`command::copper_findings`). The board's revision is taken
//! once the edit landed. A board that is closed or changed (an undo, another
//! edit) by the time the check lands answers `"drc": null` with the reason in
//! `drc_reason`, never the findings of another board, and the check is not
//! run again (ADR-0003 D1-D5; docs/DECISIONS.md, 2026-12-20). A save does not
//! change the revision, and a Save As or rename moves the check with the
//! board. Every ticket is answered once: an agent's socket request or
//! headless run, or for the person's own run its Command Log row.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::Value;

use super::deferred::{OwedWork, Waited, WaitingCommand};
use super::{ChangeSnapshot, MessageLine, RequestMessages};
use crate::app::command::{
    CheckStop, CheckedAnswer, CommandArgs, CommandOutcome, CopperChecked, answer_landed_check,
    answer_stale_check, checked_row_outcome,
};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::panels::command_log::LogOutcome;

/// Why a check that landed lists nothing: `code` for `drc_coverage`
/// (#4141), and `why` in words.
struct Stale {
    code: &'static str,
    why: &'static str,
}

/// Its board's tab closed.
const BOARD_CLOSED: Stale = Stale {
    code: "board_closed",
    why: "the board was closed before the check finished",
};

/// Its board changed meanwhile.
const BOARD_CHANGED: Stale = Stale {
    code: "board_changed",
    why: "the board changed before the check finished",
};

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
    /// A socket request's Messages lines so far and the documents'
    /// revisions before it ran, for its reply (`keep_copper_check_reply`).
    said: Vec<MessageLine>,
    before: ChangeSnapshot,
    /// The person's Command Log row of the run, settled when it lands.
    log_row: Option<u64>,
    /// Its check's stop, set when a newer edit's check starts on the board
    /// and this answer is stale (#4300).
    stop: Arc<CheckStop>,
}

impl Signex {
    /// The edit landed and its answer waits for a check: a new ticket, in
    /// flight until the check lands, and the check's stop. The checks owed
    /// older edits of the board whose answers are stale are stopped.
    pub(crate) fn owe_copper_check(&mut self, edit: CheckedEdit<'_>) -> (u64, Arc<CheckStop>) {
        owe_copper_check(self, edit)
    }

    /// The stop of the check the answer on `ticket` waits for (tests only).
    #[cfg(test)]
    pub(crate) fn copper_check_stop(&self, ticket: u64) -> Option<Arc<CheckStop>> {
        (self.agent.owed_copper.get(&ticket)).map(|owed| Arc::clone(&owed.stop))
    }

    /// Whether the command waiting on `ticket` landed its edit and waits
    /// only for its check.
    pub(crate) fn owes_copper_check(&self, ticket: u64) -> bool {
        owes_copper_check(self, ticket)
    }

    /// The socket request waiting on `ticket` for its check answers with
    /// every line it `caught` and the changes since `before`, as its answer
    /// at once would have. Nothing for a ticket that owes no check.
    pub(crate) fn keep_copper_check_reply(
        &mut self,
        ticket: u64,
        caught: RequestMessages,
        before: ChangeSnapshot,
    ) {
        keep_copper_check_reply(self, ticket, caught, before)
    }

    /// The person's run waiting on `ticket` for its check has Command Log
    /// row `seq`, settled when the check lands.
    pub(crate) fn note_copper_check_row(&mut self, ticket: u64, seq: u64) {
        note_copper_check_row(self, ticket, seq)
    }

    /// The board at `old` is now at `new` (Save As, a rename): the checks
    /// owed on it follow it, and `moved` (its revision before, the fresh
    /// one) carries a check that was current to the fresh revision (#4485).
    pub(crate) fn rekey_copper_checks(
        &mut self,
        old: &Path,
        new: &Path,
        moved: Option<(u64, u64)>,
    ) {
        rekey_copper_checks(self, old, new, moved)
    }

    /// The check of the answer waiting on its ticket landed: one fewer in
    /// flight, and its caller answered.
    pub(crate) fn copper_check_landed(&mut self, checked: &CopperChecked) -> Task<Message> {
        copper_check_landed(self, checked)
    }
}

fn owes_copper_check(app: &Signex, ticket: u64) -> bool {
    app.agent.owed_copper.contains_key(&ticket)
}

fn owe_copper_check(app: &mut Signex, edit: CheckedEdit<'_>) -> (u64, Arc<CheckStop>) {
    let waiting = app.wait_for_command(edit.command, edit.args);
    app.document_state.agent_edit_started();
    let ticket = waiting.ticket;
    let revision = app.document_state.pcb_revisions.get(edit.board).copied();
    stop_stale_checks(app, edit.board, revision);
    let stop = Arc::new(CheckStop::default());
    let owed = OwedCopperCheck {
        waiting,
        board: edit.board.to_path_buf(),
        revision,
        answer: edit.answer,
        shape: edit.shape,
        said: Vec::new(),
        before: ChangeSnapshot::new(),
        log_row: None,
        stop: Arc::clone(&stop),
    };
    app.agent.owed_copper.insert(ticket, owed);
    (ticket, stop)
}

/// A check starts on the board at `board`, now at `revision`: the checks
/// owed older edits of it taken at another revision are stopped (#4300).
/// Revisions only grow, so each of those answers is `board_changed` when
/// it lands, as it would be had it run to its end; one at this revision
/// (a dry run moves none) runs on.
fn stop_stale_checks(app: &Signex, board: &Path, revision: Option<u64>) {
    let stale = (app.agent.owed_copper.values())
        .filter(|owed| owed.board == board && owed.revision != revision);
    for owed in stale {
        owed.stop.stop();
    }
}

fn keep_copper_check_reply(
    app: &mut Signex,
    ticket: u64,
    caught: RequestMessages,
    before: ChangeSnapshot,
) {
    if let Some(owed) = app.agent.owed_copper.get_mut(&ticket) {
        owed.said = caught.finish();
        owed.before = before;
    }
}

fn note_copper_check_row(app: &mut Signex, ticket: u64, seq: u64) {
    if let Some(owed) = app.agent.owed_copper.get_mut(&ticket) {
        owed.log_row = Some(seq);
    }
}

fn rekey_copper_checks(app: &mut Signex, old: &Path, new: &Path, moved: Option<(u64, u64)>) {
    // A report names the path it was made at, so it does not move.
    app.document_state.forget_edit_checks(old);
    for owed in app.agent.owed_copper.values_mut() {
        if owed.board == old {
            owed.board = new.to_path_buf();
            // A check that was current stays current with its board; one
            // owed on the board once at `new` keeps its value: stale.
            if let Some((before, fresh)) = moved
                && owed.revision == Some(before)
            {
                owed.revision = Some(fresh);
            }
        }
    }
}

fn copper_check_landed(app: &mut Signex, checked: &CopperChecked) -> Task<Message> {
    let Some(owed) = app.agent.owed_copper.remove(&checked.ticket) else {
        tracing::warn!(
            ticket = checked.ticket,
            "a check landed that no answer waits for"
        );
        return Task::none();
    };
    app.document_state.agent_edit_landed();
    let OwedCopperCheck {
        waiting,
        board,
        revision,
        mut answer,
        shape,
        said,
        before,
        log_row,
        stop: _,
    } = owed;
    let caught = RequestMessages::after(said);
    let row = match stale_reason(app, &board, revision) {
        Some(stale) => {
            answer_stale_check(&mut answer, &shape, stale.code, stale.why);
            LogOutcome::Ok(None)
        }
        None => {
            app.document_state.keep_edit_checks(&checked.checks);
            answer_landed_check(&mut answer, &shape, &checked.found);
            checked_row_outcome(&checked.found)
        }
    };
    // The person's run waits for no reply: its row says what it found.
    if !waiting.origin.is_agent() {
        if let Some(seq) = log_row {
            app.settle_checked_row(seq, row, &answer);
        }
        return Task::none();
    }
    let outcome = landed_outcome(app, &waiting, answer);
    let id = waiting.command.as_str();
    app.answer_waiting(waiting.ticket, id, caught, &before, outcome);
    Task::none()
}

/// The landed answer as the gate a waiting request meets again lets it go:
/// the edit landed, so a gate closed meanwhile (connections off, a new
/// token) still reports it, with a note that the session ended, as written
/// files are (`OwedWork::Written`). Its `if_revision` is not read again:
/// the edit itself moved the revision.
fn landed_outcome(app: &mut Signex, waiting: &WaitingCommand, answer: Value) -> Waited {
    let what = (&waiting.command, &waiting.args);
    let written = OwedWork::Written;
    let answered = CommandOutcome::Answered(answer);
    match app.agent_gate_closed(waiting.ticket, what, written, &waiting.origin) {
        Some(why) => Waited::RanAfterSessionEnded(answered, why),
        None => Waited::Ran(answered),
    }
}

/// Why the check of the board at `path`, taken at `revision`, no longer
/// says anything of it: its tab closed, or it changed.
fn stale_reason(app: &Signex, path: &Path, revision: Option<u64>) -> Option<Stale> {
    let docs = &app.document_state;
    if !docs.has_pcb_tab(path) {
        return Some(BOARD_CLOSED);
    }
    // Any revision move counts, one for new glyphs only too: the check read
    // the old outlines (#4383).
    (docs.pcb_revisions.get(path).copied() != revision).then_some(BOARD_CHANGED)
}
