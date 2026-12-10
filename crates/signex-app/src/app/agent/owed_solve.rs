//! Owed sketch solves (SS-0b part 4, #3720; ADR-0008 D9). A
//! `footprint_sketch_move` moves the sketch at once and owes its solve.
//! Until the solve lands, each update first admits the move's issuer again
//! under its own subject and current ceiling. A denial takes the footprint's
//! owed batch back to its last finished state (ADR-0003 D3) and answers the
//! move refused; the denial's Messages line comes from the gate. A move
//! whose solve landed is answered at the end of the update that landed it.

use std::path::{Path, PathBuf};

use iced::Task;

use super::ChangeSnapshot;
use super::deferred::{OwedWork, Waited, WaitingCommand};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::library::editor::footprint::sketch_solve_task::solve_task;

/// Where the reply to a move starts from: the Messages entry before it ran
/// and the documents' revisions then.
pub(crate) struct OwedSolveOwner {
    mark: Option<u64>,
    before: ChangeSnapshot,
}

/// A move whose solve is still owed.
pub(crate) struct OwedSolve {
    footprint: PathBuf,
    waiting: WaitingCommand,
    owner: OwedSolveOwner,
    /// The editor's solve rejections once the move ran: more by the time it
    /// is answered means the solver took the move back.
    rejections: u32,
}

impl Signex {
    /// The reply's starting point for a move about to run.
    pub(crate) fn owed_solve_owner(&self) -> OwedSolveOwner {
        OwedSolveOwner {
            mark: crate::diagnostics::newest_entry_id(),
            before: self.change_snapshot(),
        }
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
        let Some(editor) = self.document_state.footprint_editors.get(path) else {
            return CommandOutcome::Ran;
        };
        if !editor.draft.content.sketch_solve.is_solve_owed() {
            return CommandOutcome::Ran;
        }
        let rejections = editor.gui.state.conflict.rejections();
        let waiting = self.wait_for_command(command, args);
        let ticket = waiting.ticket;
        let waits = waiting.origin.is_agent();
        self.agent.owed_solves.push(OwedSolve {
            footprint: path.to_path_buf(),
            waiting,
            owner,
            rejections,
        });
        if waits {
            CommandOutcome::Deferred { ticket }
        } else {
            CommandOutcome::Ran
        }
    }

    /// Admit the issuer of every owed solve again (D9), before the update
    /// runs. A denial takes the footprint's whole owed batch back, so every
    /// move in it is answered refused; the task solves the restored sketch.
    pub(crate) fn readmit_owed_solves(&mut self) -> Task<Message> {
        if self.agent.owed_solves.is_empty() {
            return Task::none();
        }
        let owed = std::mem::take(&mut self.agent.owed_solves);
        let mut denied: Vec<(PathBuf, String)> = Vec::new();
        for solve in &owed {
            if denied.iter().any(|(path, _)| *path == solve.footprint) {
                continue;
            }
            let w = &solve.waiting;
            let not_started = OwedWork::NotStarted;
            let what = (&w.command, &w.args);
            if let Some(reason) = self.agent_gate_closed(w.ticket, what, not_started, &w.origin) {
                denied.push((solve.footprint.clone(), reason));
            }
        }
        let reason_for = |path: &Path| {
            (denied.iter().find(|(denied, _)| denied == path)).map(|(_, why)| why.clone())
        };
        let mut solves = Vec::new();
        let mut refused = Vec::new();
        for solve in owed {
            match reason_for(&solve.footprint) {
                Some(why) => refused.push((solve, why)),
                None => self.agent.owed_solves.push(solve),
            }
        }
        for (path, _) in &denied {
            if let Some(request) = self.document_state.roll_back_owed_sketch(path) {
                solves.push(solve_task(path, request).map(Message::Library));
            }
        }
        self.refresh_panel_ctx();
        for (solve, why) in refused {
            self.answer_owed_solve(solve, CommandOutcome::disabled(why));
        }
        Task::batch(solves)
    }

    /// Answer every move whose solve landed during the update (D9). The
    /// solver taking a move back is said as such; a closed footprint too.
    pub(crate) fn answer_landed_solves(&mut self) {
        if self.agent.owed_solves.is_empty() {
            return;
        }
        let owed = std::mem::take(&mut self.agent.owed_solves);
        for solve in owed {
            let editor = self.document_state.footprint_editors.get(&solve.footprint);
            let outcome = match editor {
                None => {
                    CommandOutcome::disabled("the footprint closed before the move's solve landed")
                }
                Some(e) if e.draft.content.sketch_solve.is_solve_owed() => {
                    self.agent.owed_solves.push(solve);
                    continue;
                }
                Some(e) if e.gui.state.conflict.rejections() > solve.rejections => {
                    CommandOutcome::disabled(
                        "the sketch's constraints refused the move, and it was taken back",
                    )
                }
                Some(_) => CommandOutcome::Ran,
            };
            self.answer_owed_solve(solve, outcome);
        }
    }

    /// Answer the issuer of `solve`: the socket, or the headless run on its
    /// ticket. The window's move waits for no answer.
    fn answer_owed_solve(&mut self, solve: OwedSolve, outcome: CommandOutcome) {
        let OwedSolve { waiting, owner, .. } = solve;
        if !waiting.origin.is_agent() {
            return;
        }
        let id = waiting.command.as_str();
        let (mark, before) = (owner.mark, &owner.before);
        self.answer_waiting(waiting.ticket, id, mark, before, Waited::Ran(outcome));
    }
}
