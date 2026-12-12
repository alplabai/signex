//! Owed sketch solves (SS-0b part 4, #3720; ADR-0008 D9). A
//! `footprint_sketch_move` moves the sketch at once and owes its solve.
//! Until the solve lands, each update first admits the move's issuer again
//! under its own subject and current ceiling. A denial takes the footprint's
//! owed batch back to its last finished state (ADR-0003 D3) and answers the
//! move refused; the denial's Messages line comes from the gate. A move
//! whose solve landed is answered at the end of the update that landed it.
//! Its reply carries the Messages lines its run, its solve's landing, its
//! readmission and its answer logged, never others logged meanwhile (#3687).

use std::path::{Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};

use super::deferred::{OwedWork, Waited, WaitingCommand};
use super::{ChangeSnapshot, MessageLine, RequestMessages};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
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

/// A refusal with the catalog message `id`.
fn refused(id: MessageId) -> CommandOutcome {
    CommandOutcome::Disabled {
        reason: Translatable::new(id),
    }
}

impl Signex {
    /// The reply's starting point for a move about to run.
    pub(crate) fn owed_solve_owner(&self) -> OwedSolveOwner {
        OwedSolveOwner {
            caught: RequestMessages::begin(),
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
        let waits = self.agent.origin.is_agent();
        // A move that waits for no answer is owed once per footprint and
        // subject: admission decides the same for each of its ticks.
        if !waits && self.owes_unanswered(path) {
            return CommandOutcome::Ran;
        }
        let waiting = self.wait_for_command(command, args);
        let ticket = waiting.ticket;
        self.agent.owed_solves.push(OwedSolve {
            footprint: path.to_path_buf(),
            waiting,
            said: owner.caught.finish(),
            before: owner.before,
            rejections,
        });
        if waits {
            CommandOutcome::Deferred { ticket }
        } else {
            CommandOutcome::Ran
        }
    }

    /// Whether the footprint at `path` already owes a solve to a move of the
    /// current subject that waits for no answer.
    fn owes_unanswered(&self, path: &Path) -> bool {
        let subject = self.subject_of(&self.agent.origin);
        self.agent.owed_solves.iter().any(|owed| {
            let origin = &owed.waiting.origin;
            owed.footprint == path && !origin.is_agent() && self.subject_of(origin) == subject
        })
    }

    /// Admit the issuer of every owed solve again (D9), before the update
    /// runs. A denial takes the footprint's whole owed batch back and solves
    /// the sketch it restored, so every move in it is answered refused, with
    /// the lines the denial and the rollback logged.
    pub(crate) fn readmit_owed_solves(&mut self) {
        if self.agent.owed_solves.is_empty() {
            return;
        }
        let owed = std::mem::take(&mut self.agent.owed_solves);
        let mut denied: Vec<(PathBuf, String, Vec<MessageLine>)> = Vec::new();
        for solve in &owed {
            if denied.iter().any(|(path, ..)| *path == solve.footprint) {
                continue;
            }
            let w = &solve.waiting;
            let applied = OwedWork::Applied;
            let what = (&w.command, &w.args);
            let caught = RequestMessages::begin();
            if let Some(reason) = self.agent_gate_closed(w.ticket, what, applied, &w.origin) {
                denied.push((solve.footprint.clone(), reason, caught.finish()));
            }
        }
        let mut rolled_back = false;
        for (path, _, said) in &mut denied {
            let caught = RequestMessages::after(std::mem::take(said));
            rolled_back |= self.document_state.roll_back_owed_sketch(path);
            *said = caught.finish();
        }
        if rolled_back {
            self.refresh_panel_ctx();
        }
        for mut solve in owed {
            let Some((_, why, said)) = denied.iter().find(|(path, ..)| *path == solve.footprint)
            else {
                self.agent.owed_solves.push(solve);
                continue;
            };
            solve.said.extend(said.iter().cloned());
            let reason =
                Translatable::new(ids::COMMAND_NEEDS_OWED_MOVE_DENIED).arg("reason", why.clone());
            self.answer_owed_solve(solve, CommandOutcome::Disabled { reason });
        }
    }

    /// The solve owed on the footprint at `path` landed and logged `said`:
    /// every move that owed it carries those lines in its reply.
    pub(crate) fn owed_solve_landed_said(&mut self, path: &Path, said: Vec<MessageLine>) {
        for solve in &mut self.agent.owed_solves {
            if solve.footprint == path {
                solve.said.extend(said.iter().cloned());
            }
        }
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
                None => refused(ids::COMMAND_NEEDS_OWED_MOVE_CLOSED),
                Some(e) if e.draft.content.sketch_solve.is_solve_owed() => {
                    self.agent.owed_solves.push(solve);
                    continue;
                }
                Some(e) if e.gui.state.conflict.rejections() > solve.rejections => {
                    refused(ids::COMMAND_NEEDS_OWED_MOVE_REJECTED)
                }
                Some(_) => CommandOutcome::Ran,
            };
            self.answer_owed_solve(solve, outcome);
        }
    }

    /// Answer the issuer of `solve`: the socket, or the headless run on its
    /// ticket. The window's move waits for no answer.
    fn answer_owed_solve(&mut self, solve: OwedSolve, outcome: CommandOutcome) {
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
        self.answer_waiting(waiting.ticket, id, caught, &before, Waited::Ran(outcome));
    }
}
