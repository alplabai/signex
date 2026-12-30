//! The shell half of a query that may need files which are not open
//! (`state::reads`). It answers from memory when that is enough. Else it
//! reads what the query wants, in rounds, one per level of the sheet
//! hierarchy, and then runs the query's answer on a worker.
//!
//! Every round that needs a file goes through one order: admission's
//! decision for the asker, a bind of the project folder that still runs (the
//! query waits for it), the folder bound where it is, and one admitted read
//! per file. A run is parked in `AgentState::readings` between its steps,
//! and each step runs as the caller that sent the query.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::Value;
use signex_i18n_ids::{Translatable, ids};
use signex_io::{BindRefusal, StoreKey};

use super::in_words;
use super::reading_files::{FileRead, FolderLost, WantedRead, probe_sheets, read_files};
use crate::app::agent::{AgentMsg, QueryAnswered, WaitingCommand};
use crate::app::command::request::admission_refusal;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::ports::admission::{Action, NotAdmitted};
use crate::app::state::ProjectId;
use crate::app::state::project_case::fold_of;
use crate::app::state::queries::{QueryAnswer, QueryRefusal};
use crate::app::state::reads::{
    ReadPlace, ReadingQuery, SheetReads, Wanted, lies_under, why_not_bound,
};
use crate::app::{Message, Signex};
use crate::io_ports::TimeLimit;
use crate::io_ports::worker::{run_job, run_pure};
use crate::keymap::AppCommandId;
use signex_commands::permission::PermissionVerdict;

/// A query on its way to its answer.
pub(crate) struct ReadingRun {
    waiting: WaitingCommand,
    /// Whether an agent's request was being served when it was asked.
    serving: bool,
    query: ReadingQuery,
    project: ProjectId,
    /// The folder of the project in this walk.
    folder: PathBuf,
    /// The project file, which the reply names.
    file: PathBuf,
    /// Which walk `reads` is of: a step issued in an earlier one is dropped.
    walk: u32,
    reads: SheetReads,
    /// When the wait for a bind ends, counted from the first one.
    bind_wait: Option<TimeLimit>,
    /// The timer of the wait it is in now, stopped when the wait ends.
    timer: Option<iced::task::Handle>,
}

/// A step of a waiting query landed.
#[derive(Debug, Clone)]
pub struct ReadingLanded {
    walk: WalkId,
    step: Step,
}

/// The walk a step was issued in: walk `number` of the query on `ticket`.
#[derive(Debug, Clone, Copy)]
struct WalkId {
    ticket: u64,
    number: u32,
}

#[derive(Debug, Clone)]
enum Step {
    /// Whether the caller may take each open sheet asked about.
    Probed(Result<Vec<(PathBuf, bool)>, FolderLost>),
    Read(Result<Vec<FileRead>, FolderLost>),
    BindWaitEnded,
    /// A branch checkout ended and the open documents were read again: the
    /// new walk starts.
    CheckoutEnded,
    /// The worker of a probe failed.
    Failed(String),
}

impl ReadingRun {
    fn walk_id(&self) -> WalkId {
        WalkId {
            ticket: self.waiting.ticket,
            number: self.walk,
        }
    }
}

/// How a round ended, when the query was not refused.
enum Round {
    /// The run goes on when this task lands.
    GoesOn(Task<Message>),
    /// This task makes the answer; the run is over.
    Answers(Task<Message>),
}

impl Signex {
    /// A step of a query that reads files landed: the next round, its
    /// answer or its refusal.
    pub(crate) fn handle_reading_landed(&mut self, landed: ReadingLanded) -> Task<Message> {
        handle_reading_landed(self, landed)
    }

    /// A project folder was bound, refused or moved: the queries that waited
    /// for one look again.
    pub(crate) fn reads_after_bind(&mut self) -> Task<Message> {
        reads_after_bind(self)
    }

    /// A branch checkout ended, done or refused: every waiting query forgets
    /// what it read and probed. The task starts them again; it is to run once
    /// the open documents were read again.
    pub(crate) fn reads_after_checkout(&mut self) -> Task<Message> {
        reads_after_checkout(self)
    }
}

/// Run `query` for `command`. A project it cannot name is refused at once;
/// any other end comes back to the waiting request.
pub(super) fn start_reading(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    query: ReadingQuery,
) -> (CommandOutcome, Task<Message>) {
    let call = app.call_context(());
    let docs = &app.document_state;
    let named = (query.project)(docs, &call, &args.operands.values).map_err(refusal_words);
    let project = named.and_then(|id| docs.project_by_id(id).ok_or_else(project_closed));
    let project = match project {
        Ok(project) => project,
        Err(reason) => return (CommandOutcome::Disabled { reason }, Task::none()),
    };
    let (id, fold) = (project.id, fold_of(Some(project)));
    let (folder, file) = (project.dir().to_path_buf(), project.path.clone());
    let waiting = app.wait_for_command(command, args);
    let ticket = waiting.ticket;
    let run = ReadingRun {
        waiting,
        serving: call.project_documents_only,
        query,
        project: id,
        folder,
        file,
        walk: 0,
        reads: SheetReads::new(fold),
        bind_wait: None,
        timer: None,
    };
    let task = go_on(app, Box::new(run));
    (CommandOutcome::Deferred { ticket }, task)
}

fn handle_reading_landed(app: &mut Signex, landed: ReadingLanded) -> Task<Message> {
    let ReadingLanded { walk, step } = landed;
    let Some(mut run) = app.agent.readings.remove(&walk.ticket) else {
        return Task::none();
    };
    let is_stale = walk.number != run.walk;
    if is_stale || (matches!(step, Step::BindWaitEnded) && run.timer.take().is_none()) {
        // Issued before a checkout ended, or a bind ended the wait first and
        // its round runs already.
        return park(app, run, Task::none());
    }
    let taken = as_asked(app, &mut run, |app, run| take_step(app, run, step));
    match taken {
        Ok(None) => go_on(app, run),
        Ok(Some(task)) => park(app, run, task),
        Err(why) => answered(&run, Err(why)),
    }
}

fn reads_after_bind(app: &mut Signex) -> Task<Message> {
    let tickets: Vec<u64> = (app.agent.readings.iter())
        .filter(|(_, run)| run.timer.is_some())
        .map(|(ticket, _)| *ticket)
        .collect();
    Task::batch(tickets.into_iter().filter_map(|ticket| {
        let mut run = app.agent.readings.remove(&ticket)?;
        run.timer = None;
        Some(go_on(app, run))
    }))
}

fn reads_after_checkout(app: &mut Signex) -> Task<Message> {
    Task::batch(app.agent.readings.values_mut().map(|run| {
        run.walk += 1;
        run.reads = SheetReads::new(run.reads.fold());
        run.timer = None;
        Task::done(landed(run.walk_id(), Step::CheckoutEnded))
    }))
}

/// The next round of `run`.
fn go_on(app: &mut Signex, mut run: Box<ReadingRun>) -> Task<Message> {
    match as_asked(app, &mut run, round) {
        Ok(Round::GoesOn(task)) => park(app, run, task),
        Ok(Round::Answers(task)) => task,
        Err(why) => answered(&run, Err(why)),
    }
}

fn park(app: &mut Signex, run: Box<ReadingRun>, task: Task<Message>) -> Task<Message> {
    app.agent.readings.insert(run.waiting.ticket, run);
    task
}

/// Run `step` as the caller that sent the query.
fn as_asked<R>(
    app: &mut Signex,
    run: &mut ReadingRun,
    step: impl FnOnce(&mut Signex, &mut ReadingRun) -> R,
) -> R {
    let (origin, serving) = (run.waiting.origin.clone(), run.serving);
    app.as_asked(origin, serving, |app| step(app, run))
}

/// Take what `step` brought into the run. `Some`: the run waits first.
fn take_step(
    app: &mut Signex,
    run: &mut ReadingRun,
    step: Step,
) -> Result<Option<Task<Message>>, Translatable> {
    let is_only_a_start = matches!(step, Step::BindWaitEnded | Step::CheckoutEnded);
    if is_only_a_start || start_again_if_moved(app, run)? {
        return Ok(None);
    }
    if app
        .document_state
        .project_folder_renames
        .contains(&run.project)
    {
        // The folder is on its way: what was found meanwhile says nothing.
        return wait_for_bind(app, run).map(Some);
    }
    match step {
        Step::Probed(probed) => {
            let probed = probed.map_err(|lost| folder_lost(run, lost))?;
            run.reads.note_probed(probed);
        }
        Step::Read(read) => {
            let read = read.map_err(|lost| folder_lost(run, lost))?;
            take_files(app, run, read)?;
        }
        Step::Failed(why) => return Err(not_answered(why)),
        Step::BindWaitEnded | Step::CheckoutEnded => {}
    }
    Ok(None)
}

fn take_files(app: &Signex, run: &mut ReadingRun, read: Vec<FileRead>) -> Result<(), Translatable> {
    let project = app.document_state.project_by_id(run.project);
    let project = project.ok_or_else(project_closed)?;
    for file in read {
        match file {
            FileRead::Sheet(path, sheet) => {
                run.reads
                    .land_sheet(project, &path, sheet.map(|sheet| *sheet));
            }
            FileRead::Bodies(path, bodies) => run.reads.land_bodies(&path, bodies),
        }
    }
    Ok(())
}

/// Forget what was read when the project is in another folder now, or its
/// file names compare by another rule. Refused when it is closed.
fn start_again_if_moved(app: &Signex, run: &mut ReadingRun) -> Result<bool, Translatable> {
    let project = app.document_state.project_by_id(run.project);
    let project = project.ok_or_else(project_closed)?;
    let fold = fold_of(Some(project));
    if project.dir() == run.folder && fold == run.reads.fold() {
        return Ok(false);
    }
    run.folder = project.dir().to_path_buf();
    run.file.clone_from(&project.path);
    run.reads = SheetReads::new(fold);
    Ok(true)
}

fn round(app: &mut Signex, run: &mut ReadingRun) -> Result<Round, Translatable> {
    start_again_if_moved(app, run)?;
    if let Some(task) = probe_open_sheets(app, run)? {
        return Ok(Round::GoesOn(task));
    }
    let call = app.call_context(());
    let docs = &app.document_state;
    let project = docs.project_by_id(run.project).ok_or_else(project_closed)?;
    let operands = &run.waiting.args.operands.values;
    let wanted =
        (run.query.wants)(docs, &call, operands, project, &run.reads).map_err(refusal_words)?;
    if !wanted.is_empty() {
        return read_wanted(app, run, wanted).map(Round::GoesOn);
    }
    let job =
        (run.query.answer)(docs, &call, operands, project, &run.reads).map_err(refusal_words)?;
    let (waiting, document) = (run.waiting.clone(), run.file.clone());
    Ok(Round::Answers(Task::perform(run_pure(job), move |ran| {
        query_answered(waiting.clone(), document.clone(), answer_words(ran))
    })))
}

/// Ask where the open sheets not asked about yet resolve to; `None` when
/// there is none left. A caller that is not confined takes every open sheet.
fn probe_open_sheets(
    app: &Signex,
    run: &mut ReadingRun,
) -> Result<Option<Task<Message>>, Translatable> {
    let docs = &app.document_state;
    let project = docs.project_by_id(run.project).ok_or_else(project_closed)?;
    let mut sheets = run.reads.unprobed(docs, project);
    while !sheets.is_empty() && !app.is_confined() {
        run.reads
            .note_probed(sheets.into_iter().map(|path| (path, true)));
        sheets = run.reads.unprobed(docs, project);
    }
    if sheets.is_empty() {
        return Ok(None);
    }
    let (walk, folder) = (run.walk_id(), run.folder.clone());
    let probe = run_job(move || probe_sheets(&folder, sheets));
    Ok(Some(Task::perform(probe, move |probed| {
        landed(walk, probed.map_or_else(Step::Failed, Step::Probed))
    })))
}

/// Read `wanted` through the document store. A file outside the project
/// folder is not read, and says nothing about how the folder is bound.
fn read_wanted(
    app: &Signex,
    run: &mut ReadingRun,
    wanted: Vec<Wanted>,
) -> Result<Task<Message>, Translatable> {
    let subject = app.subject_of(&run.waiting.origin);
    let decision = app.row_decision(&run.waiting.command, &subject);
    if decision.verdict != PermissionVerdict::Allow {
        return Err(admission_refusal(&run.waiting.command, decision.rule));
    }
    let needed = (wanted.iter()).find(|wanted| lies_under(&run.folder, wanted.path()));
    let mut root = None;
    if let Some(needed) = needed {
        let is_binding = app.agent.journal_binds_running.contains(&run.project);
        root = match app.document_state.read_place(run.project, is_binding) {
            ReadPlace::Running => return wait_for_bind(app, run),
            ReadPlace::Bound(root) => Some(root),
            ReadPlace::Unbound(refusal) => {
                return Err(not_bound(run, needed.path(), refusal.as_ref()));
            }
        };
    }
    let reads = (wanted.into_iter())
        .map(|wanted| admitted_read(app, run, root.as_ref(), wanted))
        .collect::<Result<Vec<_>, _>>()?;
    let walk = run.walk_id();
    let read = read_files(app.effect_ports.clone(), run.folder.clone(), reads);
    Ok(Task::perform(read, move |read| {
        landed(walk, Step::Read(read))
    }))
}

/// The read of `wanted` under `root`, admitted for the caller and issued.
fn admitted_read(
    app: &Signex,
    run: &ReadingRun,
    root: Option<&StoreKey>,
    wanted: Wanted,
) -> Result<WantedRead, Translatable> {
    let Some(root) = root else {
        return Ok(WantedRead {
            wanted,
            issued: None,
        });
    };
    let command = &run.waiting.command;
    let subject = app.subject_of(&run.waiting.origin);
    let action = Action::of(app.command_metadata(command));
    let issued = (app.document_state)
        .admit_query_read(&subject, &action, run.project, root, wanted.path())
        .map_err(|refused| match refused {
            NotAdmitted::Decided(decision) => admission_refusal(command, decision.rule),
            refused => not_answered(refused.to_string()),
        })?;
    Ok(WantedRead { wanted, issued })
}

/// Wait until the project folder is bound where it is, or refuse once the
/// wait is over (`AgentState::read_bind_wait`).
fn wait_for_bind(app: &Signex, run: &mut ReadingRun) -> Result<Task<Message>, Translatable> {
    let wait = app.agent.read_bind_wait;
    let limit = *run
        .bind_wait
        .get_or_insert_with(|| TimeLimit::starting(wait));
    let left = limit.left();
    if left.is_zero() {
        return Err(about_folder(run, ids::COMMAND_NEEDS_READ_STILL_BINDING));
    }
    let walk = run.walk_id();
    let (timer, handle) = Task::perform(crate::io_ports::sleep(left), move |()| {
        landed(walk, Step::BindWaitEnded)
    })
    .abortable();
    run.timer = Some(handle.abort_on_drop());
    Ok(timer)
}

fn landed(walk: WalkId, step: Step) -> Message {
    Message::Agent(AgentMsg::ReadingLanded(Box::new(ReadingLanded {
        walk,
        step,
    })))
}

/// End the run with `answer`, as a message of its own: the request it
/// answers may still be on its way to waiting.
fn answered(run: &ReadingRun, answer: Result<Value, Translatable>) -> Task<Message> {
    let (waiting, document) = (run.waiting.clone(), run.file.clone());
    Task::done(query_answered(waiting, document, answer))
}

fn query_answered(
    waiting: WaitingCommand,
    document: PathBuf,
    answer: Result<Value, Translatable>,
) -> Message {
    Message::Agent(AgentMsg::QueryAnswered(Box::new(QueryAnswered {
        waiting,
        document,
        answer,
    })))
}

fn answer_words(ran: Result<QueryAnswer, String>) -> Result<Value, Translatable> {
    ran.map_err(not_answered)?
        .map(in_words)
        .map_err(refusal_words)
}

fn refusal_words(refusal: QueryRefusal) -> Translatable {
    match refusal {
        QueryRefusal::Text(why) => not_answered(why),
        QueryRefusal::Named(reason) | QueryRefusal::DiagramNotOpen(reason) => reason,
    }
}

fn not_answered(why: String) -> Translatable {
    Translatable::new(ids::COMMAND_NEEDS_READ_NOT_ANSWERED).arg("why", why)
}

fn project_closed() -> Translatable {
    Translatable::new(ids::COMMAND_NEEDS_READ_PROJECT_CLOSED)
}

fn folder_lost(run: &ReadingRun, lost: FolderLost) -> Translatable {
    about_folder(
        run,
        match lost {
            FolderLost::Changed => ids::COMMAND_NEEDS_READ_FOLDER_CHANGED,
            FolderLost::Gone => ids::COMMAND_NEEDS_READ_FOLDER_GONE,
        },
    )
}

fn not_bound(run: &ReadingRun, file: &Path, refusal: Option<&BindRefusal>) -> Translatable {
    let reason = match refusal {
        Some(refusal) => {
            about_folder(run, ids::COMMAND_NEEDS_READ_NOT_BOUND).arg("why", why_not_bound(refusal))
        }
        None => about_folder(run, ids::COMMAND_NEEDS_READ_NEVER_BOUND),
    };
    reason.arg("file", file.display().to_string())
}

fn about_folder(run: &ReadingRun, id: signex_i18n_ids::MessageId) -> Translatable {
    Translatable::new(id).arg("folder", run.folder.display().to_string())
}
