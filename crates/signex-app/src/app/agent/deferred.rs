//! An agent's edit that waits for its disk reads (#2199, decision
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6771692137): the
//! request is answered when the edit has run on their completion, never when
//! it was dispatched. A headless run takes the outcome by its ticket instead.
//! A check (`check_erc`, `check_drc`) waits for its run the same way. See
//! `command::edit_reads` and `docs/AGENT_EDITS.md`, "Edits that read the
//! disk". A request that waits for the person's approval (#2274,
//! `permission.rs`) is answered on its ticket the same way.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::{RuleId, Subject};
use signex_i18n::{Translatable, ids, t};

use super::answered_refusal::{
    PROJECT_MOVED, answered_reason, journal_answered_denial, project_moved,
};
use super::reply::{RequestMessages, outcome_verdict};
use super::{AgentReply, ChangeSnapshot};
use crate::app::command::queries::CheckFinished;
use crate::app::command::request::admission_reason;
use crate::app::command::{
    AgentGatePassed, CommandArgs, CommandOutcome, CommandRequest, ReadsLoaded, RequestOutcome,
    RequestSurface, read_before_refusal, run_operands,
};
use crate::app::core::event::DocumentChanged;
use crate::app::core::ports::admission::{ConsentProof, ConsentRequest, OwedMark, RunRight};
use crate::app::state::reads::ReadRevision;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// What the reply to a waiting request needs: the request's id and caller,
/// the session token it was let in with, and its `if_revision`, checked
/// again when its work lands, as are the mode its connection `peer` meets
/// and admission's subject step for its `subject` (ADR-0008 D9).
pub(crate) struct WaitingReply {
    pub(super) id: Option<String>,
    pub(super) pid: Option<u32>,
    pub(super) peer: super::AgentPeer,
    pub(super) subject: Subject,
    pub(super) reply: AgentReply,
    pub(super) token: Option<String>,
    pub(super) if_revision: Option<u64>,
    /// The state of the documents when it was asked for: a point or a pin it
    /// names was read by then (#4445).
    pub(super) asked_at: ReadRevision,
    /// What it changed before it began to wait, for its reply. `None` while
    /// it runs on.
    pub(super) events: Option<Vec<DocumentChanged>>,
    /// Its connection (`reply`'s) closed while it waited (#3701): the gate
    /// turns it away. It stays in the queue, never read as a headless run's.
    pub(super) closed: bool,
}

/// The request just run waits on `ticket` for its own work; `if_revision`
/// is the one it was sent with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DeferredRequest {
    pub(crate) ticket: u64,
    pub(crate) if_revision: Option<u64>,
}

/// What a waiting request came to once its work landed.
pub(super) enum Waited {
    /// It ran, or was turned away at the gate.
    Ran(CommandOutcome),
    /// Its files were written, and the gate closed meanwhile: the outcome,
    /// with a note why the session ended (#3700).
    RanAfterSessionEnded(CommandOutcome, String),
    /// The request path answered it: its `if_revision` no longer held
    /// (nothing ran), or a request the person allowed ran (#2274).
    Request(RequestOutcome),
}

/// Whether the owed work behind a waiting request has had its effect yet.
/// Only work that has not, or whose change is made but still owes more,
/// meets the permission mode again (#3684): an export's worker may already
/// have written its files, and its reply must say what happened.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwedWork {
    /// The change is still to be made (in the finish step, or by a run in
    /// full): it meets the mode again first.
    NotStarted,
    /// The change is made and what it owes is not (a sketch move's solve,
    /// ADR-0008 D9): it meets the mode again before that lands, and is taken
    /// back when denied.
    Applied,
    /// A request the person's recorded answer let in (ADR-0008 D7), about
    /// to run in full: it meets admission again first, with the core's proof
    /// that it used its consent ticket.
    Answered(ConsentProof),
    /// The work had its effect off the UI thread, or only answers: what is
    /// left reports it.
    Done,
    /// The worker wrote the request's files: what is left reports them even
    /// when the gate closed meanwhile, with a note that the session ended,
    /// never a refusal (#3700).
    Written,
}

impl OwedWork {
    /// What admission reads of it as owed work (#3684, #3731).
    pub(super) fn owed_mark(self) -> Option<OwedMark> {
        match self {
            Self::NotStarted => Some(OwedMark::NotStarted),
            Self::Applied => Some(OwedMark::Applied),
            Self::Answered(_) | Self::Done | Self::Written => None,
        }
    }
}

/// A command run with operands that waits on its own off-thread work (a file
/// read): what answering it once the work lands needs.
#[derive(Debug, Clone, PartialEq)]
pub struct WaitingCommand {
    pub(crate) ticket: u64,
    pub(crate) command: AppCommandId,
    pub(crate) args: CommandArgs,
    pub(crate) origin: super::Origin,
}

/// A query whose work ran off the UI thread (`query_bom`, #2938;
/// `query_rail_budget`, #2943): the request it answers, the document it
/// named and its answer, or why there is none, in the query's own words.
#[derive(Debug, Clone)]
pub struct QueryAnswered {
    pub(crate) waiting: WaitingCommand,
    pub(crate) document: std::path::PathBuf,
    pub(crate) answer: Result<serde_json::Value, signex_i18n::Translatable>,
}

impl Signex {
    /// The work of a query landed: answer its caller with it. A query writes
    /// no edit journal line.
    pub(crate) fn handle_query_answered(&mut self, answered: QueryAnswered) -> Task<Message> {
        handle_query_answered(self, answered)
    }

    /// Start waiting for `command`: a new ticket, answered by
    /// [`Signex::finish_waiting_command`].
    pub(crate) fn wait_for_command(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> WaitingCommand {
        wait_for_command(self, command, args)
    }

    /// The work `waiting` waited for landed and `run` makes its change (an
    /// edit worked out on a worker, a file read): `run` it on `target` and
    /// answer the socket request, or keep the outcome for the headless run.
    /// It meets the permission mode again first (#3684).
    pub(crate) fn finish_waiting_command(
        &mut self,
        waiting: WaitingCommand,
        target: &Path,
        run: impl FnOnce(&mut Self) -> CommandOutcome,
    ) -> Task<Message> {
        finish_waiting_command(self, waiting, target, run)
    }

    /// [`Self::finish_waiting_command`] for work that already had its effect
    /// off the UI thread (an export written, a library saved) or that only
    /// answers: `run` reports it, whatever the mode is now.
    pub(crate) fn finish_completed_command(
        &mut self,
        waiting: WaitingCommand,
        target: &Path,
        run: impl FnOnce(&mut Self) -> CommandOutcome,
    ) -> Task<Message> {
        finish_completed_command(self, waiting, target, run)
    }

    /// [`Self::finish_completed_command`] for an export whose worker wrote
    /// its files: `run` reports them, also after the session ended.
    pub(crate) fn finish_written_command(
        &mut self,
        waiting: WaitingCommand,
        target: &Path,
        run: impl FnOnce(&mut Self) -> CommandOutcome,
    ) -> Task<Message> {
        finish_written_command(self, waiting, target, run)
    }

    /// For owed work whose change is made before its finish step (#3703):
    /// `None` while the gate a not-started finish meets is open, so the change
    /// may be made and the request finished with
    /// [`Self::finish_completed_command`]. Otherwise the request is turned
    /// away as a new one would be, with nothing changed, and the task that
    /// left is returned.
    pub(crate) fn turn_away_owed_change(
        &mut self,
        waiting: &WaitingCommand,
        target: &Path,
    ) -> Option<Task<Message>> {
        turn_away_owed_change(self, waiting, target)
    }

    /// [`Self::finish_waiting_command`] with what is `owed` given.
    pub(crate) fn finish_owed_command(
        &mut self,
        waiting: WaitingCommand,
        target: &Path,
        owed: OwedWork,
        run: impl FnOnce(&mut Self) -> CommandOutcome,
    ) -> Task<Message> {
        finish_owed_command(self, waiting, target, owed, run)
    }

    /// The reads of a waiting edit landed: run it (`command::edit_reads`) and
    /// answer the socket request that started it, or keep the outcome for the
    /// headless run that waits on its ticket.
    pub(crate) fn handle_edit_reads_loaded(&mut self, loaded: ReadsLoaded) -> Task<Message> {
        handle_edit_reads_loaded(self, loaded)
    }

    /// Refuse the waiting request on `ticket`: its caller (the socket, or a
    /// headless run by `ticket`) is answered with `reason`, and what it
    /// waited for does not run. So ends an edit whose reads, or a check whose
    /// run, landed while a branch switch's checkout runs (#3076), and a query
    /// whose work outlasted its time over a switch.
    pub(crate) fn refuse_waiting(&mut self, ticket: u64, id: &str, reason: Translatable) {
        refuse_waiting(self, ticket, id, reason)
    }

    /// The run of a check finished: answer its caller with the report. A
    /// query writes no edit journal line.
    pub(crate) fn handle_check_finished(&mut self, finished: &CheckFinished) -> Task<Message> {
        handle_check_finished(self, finished)
    }

    /// A command that waited for a read of its own (the project's reuse
    /// blocks, #2410; the reuse listing, #3756) runs now that it landed, as
    /// the caller and channel that sent it, journaled like an edit that did
    /// not wait, and its caller is answered (the socket, or a headless run by
    /// `ticket`). A run that waits again (another read, its write) moves its
    /// caller to that ticket, answered when that work lands (#3792).
    pub(crate) fn rerun_after_read(
        &mut self,
        ticket: u64,
        command: &AppCommandId,
        args: &CommandArgs,
        document: &Path,
        origin: super::Origin,
        serving: bool,
    ) -> Task<Message> {
        rerun_after_read(self, ticket, command, args, document, origin, serving)
    }

    /// [`Self::rerun_after_read`] of the command or query `waiting`, with the
    /// ticket its caller waits on now when the run waits again.
    pub(crate) fn rerun_waiting(
        &mut self,
        waiting: WaitingCommand,
        document: &Path,
        serving: bool,
    ) -> (Task<Message>, Option<u64>) {
        rerun_waiting(self, waiting, document, serving)
    }

    /// [`Self::rerun_after_read`] for a command run again on the reuse
    /// listing it waited for (#3756), which names no document.
    pub(crate) fn rerun_on_reuse_listing(
        &mut self,
        ticket: u64,
        command: &AppCommandId,
        args: &CommandArgs,
        origin: super::Origin,
        serving: bool,
    ) -> Task<Message> {
        rerun_on_reuse_listing(self, ticket, command, args, origin, serving)
    }

    /// The run of [`Self::rerun_after_read`], before its caller is answered:
    /// the lines it logged and the snapshot the answer needs, and the outcome.
    fn rerun_in_full(
        &mut self,
        ticket: u64,
        command: &AppCommandId,
        args: &CommandArgs,
        document: &Path,
        origin: super::Origin,
        serving: bool,
    ) -> (RequestMessages, ChangeSnapshot, Waited, Task<Message>) {
        rerun_in_full(self, ticket, command, args, document, origin, serving)
    }

    /// The request waiting on `ticket` now waits on `next`: a socket
    /// request's reply moves there, and a headless run follows the move to
    /// `next` (`settle_deferred`).
    fn move_waiting(&mut self, ticket: u64, next: u64) {
        move_waiting(self, ticket, next)
    }

    /// Answer the request parked on `ticket` for the person's approval
    /// (#2274) with a refusal: denied, timed out or its connection closed.
    pub(super) fn answer_parked(
        &mut self,
        ticket: u64,
        id: &str,
        reason: signex_i18n::Translatable,
    ) {
        answer_parked(self, ticket, id, reason)
    }

    /// The person allowed the request parked on `ticket` (#2274): it meets
    /// the gate again, in this order (connections on, the same token, its
    /// document open, admission again for the subject stamped when it
    /// arrived, its row and a mode that does not refuse it (ADR-0008 D7, D9;
    /// #3684), then its `if_revision` and the branch a point or a pin it
    /// names was read on (#4445)), then runs as `origin` and that
    /// subject as it would have at once, one undo step and journaled. An
    /// edit that now waits for its reads moves its reply to that ticket.
    /// `project` is the named document's project, whose journal a
    /// turned-away line goes to (`None`: every open project's).
    pub(super) fn run_after_approval(
        &mut self,
        ticket: u64,
        request: CommandRequest,
        project: Option<PathBuf>,
        origin: super::Origin,
    ) -> Task<Message> {
        run_after_approval(self, ticket, request, project, origin)
    }

    /// The gate a waiting request meets again when its work lands: turned
    /// away when the gate closed meanwhile, refused when its `if_revision`
    /// no longer holds (as at request time: nothing runs and no journal line
    /// is written), else `run`. `owed` says whether its work has had an
    /// effect yet (files already `Written` are reported, never turned away
    /// and whatever the document's revision is by then),
    /// and the origin it runs as.
    fn run_waiting(
        &mut self,
        ticket: u64,
        command: &AppCommandId,
        args: &CommandArgs,
        target: &Path,
        (owed, origin): (OwedWork, &super::Origin),
        run: impl FnOnce(&mut Self) -> (CommandOutcome, Task<Message>),
    ) -> (Waited, Task<Message>) {
        run_waiting(self, ticket, command, args, target, (owed, origin), run)
    }

    /// Turned away at the gate, as at request time: an access event, no edit
    /// line.
    fn turned_away_waiting(
        &mut self,
        ticket: u64,
        target: &Path,
        reason: String,
    ) -> (CommandOutcome, Task<Message>) {
        turned_away_waiting(self, ticket, target, reason)
    }

    /// [`Self::turned_away_waiting`] with the project already known.
    fn turned_away_in(
        &mut self,
        ticket: u64,
        named: Option<PathBuf>,
        reason: String,
    ) -> (CommandOutcome, Task<Message>) {
        turned_away_in(self, ticket, named, reason)
    }

    /// Answer the socket request waiting on `ticket` with `outcome` and the
    /// Messages lines it `caught`, or keep it for the headless run that waits
    /// on the ticket.
    pub(super) fn answer_waiting(
        &mut self,
        ticket: u64,
        id: &str,
        caught: RequestMessages,
        before: &ChangeSnapshot,
        outcome: Waited,
    ) {
        answer_waiting(self, ticket, id, caught, before, outcome)
    }

    /// Why a socket request waiting on `ticket` may no longer run: its
    /// connection closed (#3701), or the gate a new request meets fails
    /// (agent connections on and listening, the session
    /// token unchanged, the document one of an open project's), checked again
    /// when its work lands or the person allowed it, and for `owed` work that
    /// has not started or still owes more, admission again under the subject
    /// the request was stamped with (ADR-0008 D7, D9): a mode that now asks
    /// lets work not started run, one that refuses does not (#3684), and
    /// one that asks denies work whose change is made (#3731). Work with no
    /// socket (a headless run's, the window's) meets admission again under
    /// the subject its `origin` stamps, for every origin (D9). A denial is
    /// said in Messages with its rule.
    pub(super) fn agent_gate_closed(
        &mut self,
        ticket: u64,
        (command, args): (&AppCommandId, &CommandArgs),
        owed: OwedWork,
        origin: &super::Origin,
    ) -> Option<String> {
        agent_gate_closed(self, ticket, (command, args), owed, origin)
    }

    /// Owed work admission denied on re-admission (ADR-0008 D9): the holder
    /// is told in Messages with the rule id, and the caller gets the reason.
    fn owed_work_denied(&self, command: &AppCommandId, rule: RuleId) -> String {
        owed_work_denied(self, command, rule)
    }

    /// The outcome of the edit waiting on `ticket`, once it ran.
    pub(crate) fn take_finished_edit(&mut self, ticket: u64) -> Option<CommandOutcome> {
        take_finished_edit(self, ticket)
    }
}

fn handle_query_answered(app: &mut Signex, answered: QueryAnswered) -> Task<Message> {
    let QueryAnswered {
        waiting,
        document,
        answer,
    } = answered;
    app.finish_completed_command(waiting, &document, move |_| match answer {
        Ok(value) => CommandOutcome::Answered(value),
        Err(reason) => CommandOutcome::Disabled { reason },
    })
}

fn wait_for_command(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> WaitingCommand {
    let edits = &mut app.document_state.agent_edits;
    edits.tickets += 1;
    let ticket = edits.tickets;
    waiting_on(app, ticket, command, args)
}

/// The request running now, which waits on `ticket`.
pub(crate) fn waiting_on(
    app: &Signex,
    ticket: u64,
    command: &AppCommandId,
    args: &CommandArgs,
) -> WaitingCommand {
    WaitingCommand {
        ticket,
        command: command.clone(),
        args: args.clone(),
        origin: app.agent.origin.clone(),
    }
}

fn finish_waiting_command(
    app: &mut Signex,
    waiting: WaitingCommand,
    target: &Path,
    run: impl FnOnce(&mut Signex) -> CommandOutcome,
) -> Task<Message> {
    app.finish_owed_command(waiting, target, OwedWork::NotStarted, run)
}

fn finish_completed_command(
    app: &mut Signex,
    waiting: WaitingCommand,
    target: &Path,
    run: impl FnOnce(&mut Signex) -> CommandOutcome,
) -> Task<Message> {
    app.finish_owed_command(waiting, target, OwedWork::Done, run)
}

fn finish_written_command(
    app: &mut Signex,
    waiting: WaitingCommand,
    target: &Path,
    run: impl FnOnce(&mut Signex) -> CommandOutcome,
) -> Task<Message> {
    app.finish_owed_command(waiting, target, OwedWork::Written, run)
}

fn turn_away_owed_change(
    app: &mut Signex,
    waiting: &WaitingCommand,
    target: &Path,
) -> Option<Task<Message>> {
    let (ticket, command, args) = (waiting.ticket, &waiting.command, &waiting.args);
    let not_started = OwedWork::NotStarted;
    let reason = app.agent_gate_closed(ticket, (command, args), not_started, &waiting.origin)?;
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    let (outcome, task) = app.turned_away_waiting(ticket, target, reason);
    app.answer_waiting(
        ticket,
        command.as_str(),
        caught,
        &before,
        Waited::Ran(outcome),
    );
    Some(task)
}

fn finish_owed_command(
    app: &mut Signex,
    waiting: WaitingCommand,
    target: &Path,
    owed: OwedWork,
    run: impl FnOnce(&mut Signex) -> CommandOutcome,
) -> Task<Message> {
    if let Some(goes_on) = app.read_again_if_changed(waiting.ticket) {
        return goes_on;
    }
    let WaitingCommand {
        ticket,
        command,
        args,
        origin,
    } = waiting;
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    let owed = (owed, &origin.clone());
    let (outcome, task) = app.run_waiting(ticket, &command, &args, target, owed, |app| {
        app.with_origin(origin, |app| {
            app.stamped_by_origin(&command, &args, |app| {
                app.journaled(&command, &args, |app| (run(app), Task::none()))
            })
        })
    });
    app.answer_waiting(ticket, command.as_str(), caught, &before, outcome);
    task
}

fn handle_edit_reads_loaded(app: &mut Signex, loaded: ReadsLoaded) -> Task<Message> {
    let ticket = loaded.ticket;
    if let Some(goes_on) = app.read_again_if_changed(ticket) {
        return goes_on;
    }
    let id = loaded.command.as_str().to_string();
    // The reply reports what this run does: what other requests or the
    // person changed and logged while the reads ran is not the agent's
    // (its first pass was refused with nothing applied).
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    let (command, args) = (loaded.command.clone(), loaded.args.clone());
    let target = loaded.target.clone();
    // A socket or headless edit is journaled as one that did not wait.
    // Only its reads ran: the edit itself runs now.
    let origin = loaded.origin.clone();
    let what = (&command, &args);
    let (outcome, task) = run_after_wait(app, ticket, what, &target, &origin, |app, right| {
        app.with_origin(loaded.origin.clone(), |app| {
            app.stamped_by_origin(&command, &args, |app| {
                app.journaled(&command, &args, |app| app.run_with_reads(loaded, right))
            })
        })
    });
    app.answer_waiting(ticket, &id, caught, &before, outcome);
    task
}

fn refuse_waiting(app: &mut Signex, ticket: u64, id: &str, reason: Translatable) {
    app.agent.readings.remove(&ticket);
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    let refused = Waited::Ran(CommandOutcome::Disabled { reason });
    app.answer_waiting(ticket, id, caught, &before, refused);
}

fn handle_check_finished(app: &mut Signex, finished: &CheckFinished) -> Task<Message> {
    // Kept whether or not its caller is still answered (#4093).
    app.land_drc_check_run(finished);
    let request = &finished.request;
    // Before the run gets a number: one that is not answered is not kept.
    if let Some(goes_on) = app.read_again_if_changed(request.ticket) {
        return goes_on;
    }
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    let (outcome, task) = app.run_waiting(
        request.ticket,
        &request.command,
        &request.args,
        &request.document,
        // Done: a check is not admitted again, so no origin is read.
        (OwedWork::Done, &super::Origin::Person),
        |app| (app.check_answer(finished), Task::none()),
    );
    let id = request.command.as_str().to_string();
    app.answer_waiting(request.ticket, &id, caught, &before, outcome);
    task
}

fn rerun_after_read(
    app: &mut Signex,
    ticket: u64,
    command: &AppCommandId,
    args: &CommandArgs,
    document: &Path,
    origin: super::Origin,
    serving: bool,
) -> Task<Message> {
    let waiting = WaitingCommand {
        ticket,
        command: command.clone(),
        args: args.clone(),
        origin,
    };
    app.rerun_waiting(waiting, document, serving).0
}

fn rerun_waiting(
    app: &mut Signex,
    waiting: WaitingCommand,
    document: &Path,
    serving: bool,
) -> (Task<Message>, Option<u64>) {
    let WaitingCommand {
        ticket,
        command,
        args,
        origin,
    } = waiting;
    let (caught, before, outcome, task) =
        app.rerun_in_full(ticket, &command, &args, document, origin, serving);
    if let Waited::Ran(CommandOutcome::Deferred { ticket: next }) = outcome
        && next != ticket
    {
        app.move_waiting(ticket, next);
        return (task, Some(next));
    }
    app.answer_waiting(ticket, command.as_str(), caught, &before, outcome);
    (task, None)
}

fn rerun_on_reuse_listing(
    app: &mut Signex,
    ticket: u64,
    command: &AppCommandId,
    args: &CommandArgs,
    origin: super::Origin,
    serving: bool,
) -> Task<Message> {
    let document = Path::new("");
    app.rerun_after_read(ticket, command, args, document, origin, serving)
}

fn rerun_in_full(
    app: &mut Signex,
    ticket: u64,
    command: &AppCommandId,
    args: &CommandArgs,
    document: &Path,
    origin: super::Origin,
    serving: bool,
) -> (RequestMessages, ChangeSnapshot, Waited, Task<Message>) {
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    // Nothing of the command ran before its read: it runs in full now.
    let asker = origin.clone();
    let what = (command, args);
    let (outcome, task) = run_after_wait(app, ticket, what, document, &asker, |app, right| {
        app.as_asked(origin, serving, |app| {
            app.stamped_by_origin(command, args, |app| {
                app.journaled(command, args, |app| match app.run_query(command, args) {
                    Some(ran) => ran,
                    None => run_operands(app, right, command, args),
                })
            })
        })
    });
    (caught, before, outcome, task)
}

fn move_waiting(app: &mut Signex, ticket: u64, next: u64) {
    match app.agent.waiting.remove(&ticket) {
        Some(mut waiting) => {
            waiting.events = Some(app.agent.request_events.end());
            app.agent.waiting.insert(next, waiting);
        }
        None => app.document_state.move_finished_edit(ticket, next),
    }
}

fn answer_parked(app: &mut Signex, ticket: u64, id: &str, reason: signex_i18n::Translatable) {
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    let outcome = Waited::Ran(CommandOutcome::Disabled { reason });
    app.answer_waiting(ticket, id, caught, &before, outcome);
}

fn run_after_approval(
    app: &mut Signex,
    ticket: u64,
    request: CommandRequest,
    project: Option<PathBuf>,
    origin: super::Origin,
) -> Task<Message> {
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    resume_events(app, ticket);
    // The request uses its consent ticket, once, and only while it still
    // hashes to what the person was asked (ADR-0008 D7).
    let operands = super::consent::consent_operands(&request);
    let asked = ConsentRequest {
        command: request.command.as_str(),
        operands: &operands,
    };
    let consent = (app.document_state).take_consent(ticket, &asked, project.as_deref());
    let CommandRequest { command, args, .. } = request;
    let id = command.as_str().to_string();
    let gate = match consent {
        Err(rule) => {
            journal_answered_denial(app, ticket, &origin, (&command, &args), rule);
            Some(answered_reason(app, ticket, (&command, &args), rule))
        }
        // The person was asked about the project the document was in then
        // (#4338): which project an open board is in follows its tab, so a
        // tab closed or opened meanwhile can move it. The request then runs
        // nowhere; the agent asks again.
        Ok(_) if project_moved(app, &args, project.as_deref()) => {
            let rule = RuleId::ConsentStale;
            journal_answered_denial(app, ticket, &origin, (&command, &args), rule);
            Some(PROJECT_MOVED.to_string())
        }
        Ok(proof) => {
            let answered = OwedWork::Answered(proof);
            app.agent_gate_closed(ticket, (&command, &args), answered, &origin)
        }
    };
    if let Some(reason) = gate {
        let (outcome, task) = app.turned_away_in(ticket, project, reason);
        app.answer_waiting(ticket, &id, caught, &before, Waited::Ran(outcome));
        return task;
    }
    if let Some(refused) = changed_since_asked(app, ticket, (&command, &args)) {
        app.answer_waiting(ticket, &id, caught, &before, refused);
        return Task::none();
    }
    let args = still_agreed(app, ticket, args);
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    // The subject the socket stamped when the request arrived.
    let subject = match app.agent.waiting.get(&ticket) {
        Some(waiting) => waiting.subject.clone(),
        None => app.agent_subject(),
    };
    let (outcome, task) = app.with_origin(origin, |app| {
        app.run_command_request(surface, subject, CommandRequest::new(command, args))
    });
    if let RequestOutcome::Waiting { ticket: next } = outcome {
        if let Some(mut waiting) = app.agent.waiting.remove(&ticket) {
            waiting.events = Some(app.agent.request_events.end());
            app.agent.waiting.insert(next, waiting);
        }
        app.keep_copper_check_reply(next, caught, before);
        return task;
    }
    app.answer_waiting(ticket, &id, caught, &before, Waited::Request(outcome));
    task
}

/// Why the request the person allowed does not run: its document is not at
/// its `if_revision`, or it names a place of the branch before or carries a
/// choice from an answer about that (#4445).
fn changed_since_asked(
    app: &mut Signex,
    ticket: u64,
    (command, args): (&AppCommandId, &CommandArgs),
) -> Option<Waited> {
    let waiting = app.agent.waiting.get(&ticket)?;
    let (expected, asked_at) = (waiting.if_revision, waiting.asked_at);
    if let Some(expected) = expected
        && let Some(refusal) = app.revision_refusal(args, expected)
    {
        return Some(Waited::Request(refusal));
    }
    let reason = read_before_refusal(app, (command, args), asked_at)?;
    Some(Waited::Ran(CommandOutcome::Disabled { reason }))
}

/// `args` as they hold at the person's Allow: the word to replace a file does
/// not when a switch changed files since the request was sent, because another
/// file may be there now (#4445).
fn still_agreed(app: &Signex, ticket: u64, args: CommandArgs) -> CommandArgs {
    let asked_at = (app.agent.waiting.get(&ticket)).map(|waiting| waiting.asked_at);
    if asked_at.is_some_and(|asked_at| app.document_state.branch_changed_since(asked_at)) {
        return args.without_replacing();
    }
    args
}

/// The socket request of `ticket` goes on: its events gather again, after
/// those from before it waited. A headless run's gather over its whole run.
fn resume_events(app: &mut Signex, ticket: u64) {
    let waiting = app.agent.waiting.get_mut(&ticket);
    if let Some(earlier) = waiting.and_then(|waiting| waiting.events.take()) {
        app.agent.request_events.begin(earlier);
    }
}

fn run_waiting(
    app: &mut Signex,
    ticket: u64,
    command: &AppCommandId,
    args: &CommandArgs,
    target: &Path,
    (owed, origin): (OwedWork, &super::Origin),
    run: impl FnOnce(&mut Signex) -> (CommandOutcome, Task<Message>),
) -> (Waited, Task<Message>) {
    resume_events(app, ticket);
    let ended = match app.agent_gate_closed(ticket, (command, args), owed, origin) {
        Some(reason) if owed == OwedWork::Written => Some(reason),
        Some(reason) => {
            let (outcome, task) = app.turned_away_waiting(ticket, target, reason);
            return (Waited::Ran(outcome), task);
        }
        None => None,
    };
    run_let_in(app, ticket, (command, args), (owed, ended, origin), run)
}

/// [`run_waiting`] for a command that runs in full now that what it waited
/// for landed: `run` gets the right it runs on.
fn run_after_wait(
    app: &mut Signex,
    ticket: u64,
    (command, args): (&AppCommandId, &CommandArgs),
    target: &Path,
    origin: &super::Origin,
    run: impl FnOnce(&mut Signex, RunRight) -> (CommandOutcome, Task<Message>),
) -> (Waited, Task<Message>) {
    resume_events(app, ticket);
    let right = match right_after_wait(app, ticket, (command, args), origin) {
        Ok(right) => right,
        Err(reason) => {
            let (outcome, task) = app.turned_away_waiting(ticket, target, reason);
            return (Waited::Ran(outcome), task);
        }
    };
    let let_in = (OwedWork::NotStarted, None, origin);
    run_let_in(app, ticket, (command, args), let_in, |app| run(app, right))
}

/// The part of [`run_waiting`] behind its gate; `ended` says why the session
/// of written work ended.
fn run_let_in(
    app: &mut Signex,
    ticket: u64,
    (command, args): (&AppCommandId, &CommandArgs),
    (owed, ended, origin): (OwedWork, Option<String>, &super::Origin),
    run: impl FnOnce(&mut Signex) -> (CommandOutcome, Task<Message>),
) -> (Waited, Task<Message>) {
    // Written files are reported: "nothing ran" would be wrong of them.
    let expected = (app.agent.waiting.get(&ticket))
        .filter(|_| owed != OwedWork::Written)
        .and_then(|waiting| waiting.if_revision);
    if let Some(expected) = expected
        && let Some(refusal) = app.revision_refusal(args, expected)
    {
        return (Waited::Request(refusal), Task::none());
    }
    let socket = app.agent.waiting.contains_key(&ticket);
    let watch = app.watch_run();
    let label = app.client_step_label(command, args);
    let (outcome, task) = if origin.is_agent() {
        super::keeping_typed_text(app, run)
    } else {
        run(app)
    };
    // #4075: a socket request that waited for its reads names the group its
    // run made and records it as the client's step, as one that did not
    // wait. One that waits again keeps waiting.
    let waits_again = matches!(outcome, CommandOutcome::Deferred { .. });
    if socket && ended.is_none() && !waits_again {
        let read = app.land_waited_client_run(command, outcome, (watch, label), origin);
        return (Waited::Request(read), task);
    }
    match ended {
        Some(why) => (Waited::RanAfterSessionEnded(outcome, why), task),
        None => (Waited::Ran(outcome), task),
    }
}

fn turned_away_waiting(
    app: &mut Signex,
    ticket: u64,
    target: &Path,
    reason: String,
) -> (CommandOutcome, Task<Message>) {
    let named = app
        .document_state
        .document_project(target)
        .map(|project| project.path.clone());
    app.turned_away_in(ticket, named, reason)
}

fn turned_away_in(
    app: &mut Signex,
    ticket: u64,
    named: Option<PathBuf>,
    reason: String,
) -> (CommandOutcome, Task<Message>) {
    // With no socket there is no access event: the refusal is the
    // outcome its headless run takes.
    let refused = match app.agent.waiting.get(&ticket).map(|w| w.pid) {
        Some(pid) => app.journal_turned_away(pid, Some(&reason), named),
        None => Task::none(),
    };
    (CommandOutcome::disabled(reason), refused)
}

fn answer_waiting(
    app: &mut Signex,
    ticket: u64,
    id: &str,
    caught: RequestMessages,
    before: &ChangeSnapshot,
    outcome: Waited,
) {
    match app.agent.waiting.remove(&ticket) {
        Some(mut waiting) => {
            // Answered without going on, maybe while another request runs:
            // each reply has its own events only.
            let other = waiting.events.take().map(|earlier| {
                let other = std::mem::take(&mut app.agent.request_events);
                app.agent.request_events.begin(earlier);
                other
            });
            let verdict = match outcome {
                Waited::Ran(outcome) => outcome_verdict(app.commands.catalog(), id, outcome, None),
                Waited::RanAfterSessionEnded(outcome, why) => {
                    let (status, reason, data) =
                        outcome_verdict(app.commands.catalog(), id, outcome, None);
                    let note = format!("the agent session ended while this ran: {why}");
                    let reason = match reason {
                        Some(reason) => format!("{reason}; {note}"),
                        None => note,
                    };
                    (status, Some(reason), data)
                }
                Waited::Request(outcome) => outcome.into_channel_verdict(),
            };
            app.send_agent_reply(
                waiting.id.as_deref(),
                waiting.pid,
                caught,
                before,
                verdict,
                &waiting.reply,
            );
            if let Some(other) = other {
                app.agent.request_events = other;
            }
        }
        // A headless run's ticket. Only a socket request carries
        // `if_revision` or waits for the person, so its outcome is never
        // one of the request path's.
        None => match outcome {
            Waited::Ran(outcome) | Waited::RanAfterSessionEnded(outcome, _) => {
                app.document_state
                    .agent_edits
                    .finished
                    .insert(ticket, outcome);
            }
            Waited::Request(_) => {
                tracing::warn!(ticket, "a request outcome for a request nobody waits on");
            }
        },
    }
}

fn agent_gate_closed(
    app: &mut Signex,
    ticket: u64,
    (command, args): (&AppCommandId, &CommandArgs),
    owed: OwedWork,
    origin: &super::Origin,
) -> Option<String> {
    let asker = match socket_asker(app, ticket, (command, args)) {
        Ok(asker) => asker,
        Err(why) => return Some(why),
    };
    match owed {
        OwedWork::Done | OwedWork::Written => None,
        // A proof holds only for the ticket the core took it on (D7).
        OwedWork::Answered(proof) if asker.is_some() && !proof.is_for(ticket) => {
            Some(admission_reason(command, RuleId::DefaultDeny))
        }
        OwedWork::NotStarted | OwedWork::Applied | OwedWork::Answered(_) => {
            right_of(app, asker, (command, args), owed, origin).err()
        }
    }
}

/// [`agent_gate_closed`] for a command that runs in full now that what it
/// waited for landed: the right it runs on, or the reason it does not. The
/// right its request had is not kept over the wait (ADR-0008 D9).
fn right_after_wait(
    app: &mut Signex,
    ticket: u64,
    what: (&AppCommandId, &CommandArgs),
    origin: &super::Origin,
) -> Result<RunRight, String> {
    let asker = socket_asker(app, ticket, what)?;
    right_of(app, asker, what, OwedWork::NotStarted, origin)
}

/// The right to go on with `owed` work: of the `asker` of a socket request,
/// else of the subject behind `origin` (a headless run's, the window's).
fn right_of(
    app: &mut Signex,
    asker: Option<(Subject, super::AgentPeer)>,
    (command, args): (&AppCommandId, &CommandArgs),
    owed: OwedWork,
    origin: &super::Origin,
) -> Result<RunRight, String> {
    let asked = match asker {
        Some((subject, peer)) => app.owed_right(&subject, &peer, (command, args), owed),
        None => {
            let subject = app.subject_of(origin);
            app.row_right((command, args), &subject, &super::peer_of(origin))
        }
    };
    asked.map_err(|rule| app.owed_work_denied(command, rule))
}

/// Who sent the socket request waiting on `ticket`, `None` when none does,
/// or why the channel no longer lets it in.
fn socket_asker(
    app: &mut Signex,
    ticket: u64,
    (command, args): (&AppCommandId, &CommandArgs),
) -> Result<Option<(Subject, super::AgentPeer)>, String> {
    let Some(waiting) = app.agent.waiting.get(&ticket) else {
        return Ok(None);
    };
    // Its connection closed (#3701): no mode of a process that took its
    // pid and name decides it.
    if waiting.closed {
        return Err("the connection that sent it closed".to_string());
    }
    if !app.ui_state.agent_connections_enabled || app.agent.endpoint.is_none() {
        return Err("agent connections are off".to_string());
    }
    // Connections turned off and on again meanwhile: a new token.
    let current = app.agent.token().map(|t| t.as_str().to_string());
    if waiting.token.is_none() || waiting.token != current {
        return Err("the session token is missing or wrong".to_string());
    }
    let asker = (waiting.subject.clone(), waiting.peer.clone());
    app.check_agent_document(command, args)?;
    Ok(Some(asker))
}

fn owed_work_denied(app: &Signex, command: &AppCommandId, rule: RuleId) -> String {
    let line = t!(
        app.ui_state.i18n,
        ids::COMMAND_NEEDS_ADMISSION,
        "command" => command.as_str(),
        "rule" => rule.name(),
    );
    crate::diagnostics::log_warning(line.into_string());
    super::permission::denial_reason(command, rule)
}

fn take_finished_edit(app: &mut Signex, ticket: u64) -> Option<CommandOutcome> {
    app.document_state.agent_edits.finished.remove(&ticket)
}
