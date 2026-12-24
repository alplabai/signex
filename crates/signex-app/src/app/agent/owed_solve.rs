//! Owed sketch solves (SS-0b part 4, #3720; ADR-0008 D9). A
//! `footprint_sketch_move` moves the sketch at once and owes its solve.
//! Until the solve lands, each update first admits the move's issuer again
//! under its own subject and current ceiling; an update that only reports a
//! journal write does not (#3905). A denial takes the footprint's
//! owed batch back to its last finished state (ADR-0003 D3) and answers the
//! move refused; the denial's Messages line comes from the gate. A move
//! whose solve landed is answered at the end of the update that landed it.
//! Its reply carries the Messages lines its own run, its own readmissions
//! (passed or denied) and its answer logged, the lines of the rollback that
//! took its batch back, and the lines its solve logged on the worker and as
//! it landed. A solve and a rollback serve every move of the footprint's
//! batch, so their lines go to each of those moves; nothing else logged
//! meanwhile is in the reply (#3687).

use std::path::{Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};

use super::deferred::{OwedWork, Waited, WaitingCommand};
use super::reply::{keep_newest_lines, message_lines};
use super::{AgentMsg, ChangeSnapshot, MessageLine, RequestMessages};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::diagnostics::DiagnosticEntry;
use crate::keymap::AppCommandId;

/// Where the reply to a move starts from: the Messages lines it logs while
/// it runs and the documents' revisions before it ran.
pub(crate) struct OwedSolveOwner {
    caught: RequestMessages,
    before: ChangeSnapshot,
}

/// A move whose solve is still owed.
pub(crate) struct OwedSolve {
    footprint: PathBuf,
    waiting: WaitingCommand,
    /// The Messages lines the move caused so far, for its reply.
    said: Vec<MessageLine>,
    /// The documents' revisions before the move ran.
    before: ChangeSnapshot,
    /// The editor's solve rejections once the move ran: more by the time it
    /// is answered means the solver took the move back.
    rejections: u32,
}

impl OwedSolve {
    /// Add `lines` to what the move's reply carries. The window's move gets
    /// no reply, so it keeps none.
    fn hear(&mut self, lines: Vec<MessageLine>) {
        if self.waiting.origin.is_agent() {
            self.said.extend(lines);
            keep_newest_lines(&mut self.said);
        }
    }
}

/// A refusal with the catalog message `id`.
fn refused(id: MessageId) -> CommandOutcome {
    CommandOutcome::Disabled {
        reason: Translatable::new(id),
    }
}

impl Signex {
    /// The reply's starting point for a move about to run.
    pub(crate) fn owed_solve_owner(&self) -> OwedSolveOwner {
        owed_solve_owner(self)
    }

    /// The move ran on the footprint at `path`. If it owes a solve, its
    /// issuer owns that solve until it lands: an agent's request and a
    /// headless run wait for it on a ticket; the window's move is done.
    pub(crate) fn owe_sketch_solve(
        &mut self,
        path: &Path,
        (command, args): (&AppCommandId, &CommandArgs),
        owner: OwedSolveOwner,
    ) -> CommandOutcome {
        owe_sketch_solve(self, path, (command, args), owner)
    }

    /// Whether the footprint at `path` already owes a solve to a move of the
    /// current subject that waits for no answer.
    fn owes_unanswered(&self, path: &Path) -> bool {
        owes_unanswered(self, path)
    }

    /// [`Self::readmit_owed_solves`] before `message` runs, unless it reports
    /// a journal write. That changes no rule, mode or session, and the
    /// readmission's own admission line lands as another journal write: the
    /// two would feed each other until the solve landed (#3905). The update
    /// that lands the solve still admits first.
    pub(crate) fn readmit_owed_solves_before(&mut self, message: &Message) {
        readmit_owed_solves_before(self, message)
    }

    /// Admit the issuer of every owed solve again (D9), before the update
    /// runs. A denial takes the footprint's whole owed batch back and solves
    /// the sketch it restored, so every move in it is answered refused. A
    /// move's own check gives it its lines (the denial's, if denied); the
    /// rollback's lines go to every move of the batch.
    pub(crate) fn readmit_owed_solves(&mut self) {
        readmit_owed_solves(self)
    }

    /// The solve owed on the footprint at `path` landed: what it logged on
    /// its `worker` and what its landing `caught` go to every move that owed
    /// it, since they all caused it.
    pub(crate) fn owed_solve_landed_said(
        &mut self,
        path: &Path,
        worker: &[DiagnosticEntry],
        caught: RequestMessages,
    ) {
        owed_solve_landed_said(self, path, worker, caught)
    }

    /// Answer every move whose solve landed during the update (D9). The
    /// solver taking a move back is said as such; a closed footprint too.
    pub(crate) fn answer_landed_solves(&mut self) {
        answer_landed_solves(self)
    }

    /// Answer the issuer of `solve`: the socket, or the headless run on its
    /// ticket. The window's move waits for no answer.
    fn answer_owed_solve(&mut self, solve: OwedSolve, outcome: CommandOutcome) {
        answer_owed_solve(self, solve, outcome)
    }
}

fn owed_solve_owner(app: &Signex) -> OwedSolveOwner {
    OwedSolveOwner {
        caught: RequestMessages::begin(),
        before: app.change_snapshot(),
    }
}

fn owe_sketch_solve(
    app: &mut Signex,
    path: &Path,
    (command, args): (&AppCommandId, &CommandArgs),
    owner: OwedSolveOwner,
) -> CommandOutcome {
    let Some(editor) = app.document_state.footprint_editors.get(path) else {
        return CommandOutcome::Ran;
    };
    if !editor.draft.content.sketch_solve.is_solve_owed() {
        return CommandOutcome::Ran;
    }
    let rejections = editor.gui.state.conflict.rejections();
    let waits = app.agent.origin.is_agent();
    // A move that waits for no answer is owed once per footprint and
    // subject: admission decides the same for each of its ticks.
    if !waits && app.owes_unanswered(path) {
        return CommandOutcome::Ran;
    }
    let waiting = app.wait_for_command(command, args);
    let ticket = waiting.ticket;
    let mut owed = OwedSolve {
        footprint: path.to_path_buf(),
        waiting,
        said: Vec::new(),
        before: owner.before,
        rejections,
    };
    owed.hear(owner.caught.finish());
    app.agent.owed_solves.push(owed);
    if waits {
        CommandOutcome::Deferred { ticket }
    } else {
        CommandOutcome::Ran
    }
}

fn owes_unanswered(app: &Signex, path: &Path) -> bool {
    let subject = app.subject_of(&app.agent.origin);
    app.agent.owed_solves.iter().any(|owed| {
        let origin = &owed.waiting.origin;
        owed.footprint == path && !origin.is_agent() && app.subject_of(origin) == subject
    })
}

fn readmit_owed_solves_before(app: &mut Signex, message: &Message) {
    if !matches!(
        message,
        Message::Agent(
            AgentMsg::JournalDrained { .. } | AgentMsg::AdmissionJournalFlushedAtClose { .. }
        )
    ) {
        app.readmit_owed_solves();
    }
}

fn readmit_owed_solves(app: &mut Signex) {
    if app.agent.owed_solves.is_empty() {
        return;
    }
    let mut owed = std::mem::take(&mut app.agent.owed_solves);
    let mut denied: Vec<(PathBuf, String, Vec<MessageLine>)> = Vec::new();
    for solve in &mut owed {
        if denied.iter().any(|(path, ..)| *path == solve.footprint) {
            continue;
        }
        let w = &solve.waiting;
        let applied = OwedWork::Applied;
        let what = (&w.command, &w.args);
        let caught = RequestMessages::begin();
        let closed = app.agent_gate_closed(w.ticket, what, applied, &w.origin);
        solve.hear(caught.finish());
        if let Some(reason) = closed {
            denied.push((solve.footprint.clone(), reason, Vec::new()));
        }
    }
    let mut rolled_back = false;
    for (path, _, said) in &mut denied {
        let caught = RequestMessages::begin();
        rolled_back |= app.document_state.roll_back_owed_sketch(path);
        *said = caught.finish();
    }
    if rolled_back {
        app.refresh_panel_ctx();
    }
    for mut solve in owed {
        let Some((_, why, said)) = denied.iter().find(|(path, ..)| *path == solve.footprint) else {
            app.agent.owed_solves.push(solve);
            continue;
        };
        solve.hear(said.clone());
        let reason =
            Translatable::new(ids::COMMAND_NEEDS_OWED_MOVE_DENIED).arg("reason", why.clone());
        app.answer_owed_solve(solve, CommandOutcome::Disabled { reason });
    }
}

fn owed_solve_landed_said(
    app: &mut Signex,
    path: &Path,
    worker: &[DiagnosticEntry],
    caught: RequestMessages,
) {
    let mut said = message_lines(worker.to_vec());
    said.extend(caught.finish());
    for solve in &mut app.agent.owed_solves {
        if solve.footprint == path {
            solve.hear(said.clone());
        }
    }
}

fn answer_landed_solves(app: &mut Signex) {
    if app.agent.owed_solves.is_empty() {
        return;
    }
    let owed = std::mem::take(&mut app.agent.owed_solves);
    for solve in owed {
        let editor = app.document_state.footprint_editors.get(&solve.footprint);
        let outcome = match editor {
            None => refused(ids::COMMAND_NEEDS_OWED_MOVE_CLOSED),
            Some(e) if e.draft.content.sketch_solve.is_solve_owed() => {
                app.agent.owed_solves.push(solve);
                continue;
            }
            Some(e) if e.gui.state.conflict.rejections() > solve.rejections => {
                refused(ids::COMMAND_NEEDS_OWED_MOVE_REJECTED)
            }
            Some(_) => CommandOutcome::Ran,
        };
        app.answer_owed_solve(solve, outcome);
    }
}

fn answer_owed_solve(app: &mut Signex, solve: OwedSolve, outcome: CommandOutcome) {
    let OwedSolve {
        waiting,
        said,
        before,
        ..
    } = solve;
    if !waiting.origin.is_agent() {
        return;
    }
    let id = waiting.command.as_str();
    let caught = RequestMessages::after(said);
    app.answer_waiting(waiting.ticket, id, caught, &before, Waited::Ran(outcome));
}
