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
//!
//! A change under way does not get into an answer. A round waits while a branch
//! switch or a reload of an open document runs, and starts again from nothing
//! when `ReadRevision` moved since the walk began. One time limit holds for
//! all the waits and new starts of a run. An edit that carries a choice from
//! an earlier answer is refused where another one waits for a switch or a
//! reload ([`lost_choice`]).

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::Value;
use signex_i18n_ids::{Translatable, ids};
use signex_io::{BindRefusal, StoreKey};

use super::read_wait::{
    ParkedQuery, Purpose, ReadWait, may_read, may_work, not_in_time, out_of_date, project_closed,
    still_changing,
};
use super::reading_edit::{edit_on_sheets, edit_refused};
use super::reading_files::{FileRead, FolderLost, WantedRead, probe_sheets, read_files};
use super::whole_read::chosen_reads;
use super::{in_words, refusal_outcome, settled_work, whole_read};
use crate::app::agent::{AgentMsg, QueryAnswered, WaitingCommand};
use crate::app::command::request::admission_refusal;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::ports::admission::{Action, NotAdmitted};
use crate::app::rules_tab::rule_refusal;
use crate::app::state::project_case::fold_of;
use crate::app::state::queries::{QueryAnswer, QueryRefusal};
use crate::app::state::reads::{
    ProjectReads, ReadPlace, ReadRevision, ReadingQuery, SheetReads, Wanted, WholeRead, lies_under,
    why_not_bound,
};
use crate::app::state::{DocumentState, EditNeeds, ProjectId};
use crate::app::unread_sheets::UnreadReason;
use crate::app::{Message, Signex};
use crate::io_ports::worker::{run_job, run_pure};
use crate::keymap::AppCommandId;
use signex_commands::permission::PermissionVerdict;

/// A query on its way to its answer.
pub(crate) struct ReadingRun {
    waiting: WaitingCommand,
    /// Whether an agent's request was being served when it was asked.
    serving: bool,
    kind: Reading,
    /// The project it is about; another id once a branch switch reopened it.
    project: ProjectId,
    /// The folder of the project in this walk.
    folder: PathBuf,
    /// The project file, which the reply names.
    file: PathBuf,
    /// The state of the documents and files `reads` is of.
    revision: ReadRevision,
    reads: SheetReads,
    pub(super) wait: ReadWait,
}

/// A step of the waiting query on `ticket` landed. A run has one step under
/// way at a time.
#[derive(Debug, Clone)]
pub struct ReadingLanded {
    ticket: u64,
    step: Step,
}

#[derive(Debug, Clone)]
enum Step {
    /// Whether the caller may take each open sheet asked about.
    Probed(Result<Vec<(PathBuf, bool)>, FolderLost>),
    Read(Result<Vec<FileRead>, FolderLost>),
    /// The time to wait is over.
    WaitEnded,
    /// The worker of a probe failed.
    Failed(String),
}

/// How a round ended, when the query was not refused.
pub(super) enum Round {
    /// The run goes on when this task lands.
    GoesOn(Task<Message>),
    /// This task makes the answer; the run is over.
    Answers(Task<Message>),
    /// The sheets are read: the edit runs now.
    Edits,
}

/// What the files are read for.
enum Reading {
    Query(ReadingQuery),
    /// An edit whose plan needs its project, or the sheets of it
    /// (`super::reading_edit`).
    Edit(EditNeeds),
}

impl Signex {
    /// A step of a query that reads files landed: the next round, its
    /// answer or its refusal.
    pub(crate) fn handle_reading_landed(&mut self, landed: ReadingLanded) -> Task<Message> {
        handle_reading_landed(self, landed)
    }

    /// What a query may wait for ended, done or refused: the bind or the move
    /// of a project folder, a branch switch or the reload of an open
    /// document. The waiting queries look again, and so do those whose work
    /// a branch switch passed over.
    pub(crate) fn reads_after_wait(&mut self) -> Task<Message> {
        reads_after_wait(self)
    }

    /// A project closed: what waits looks again once this step is over, so
    /// that one over it is refused now and not at the end of its time. A
    /// branch switch opens the project again in the same step, and then the
    /// wait goes on.
    pub(crate) fn reads_after_close(&self) -> Task<Message> {
        end_waits(self)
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
    let named = (query.project)(docs, &call, &args.operands.values);
    let run = named.and_then(|id| {
        new_run(app, command, args, (id, Reading::Query(query)))
            .ok_or_else(|| QueryRefusal::Named(project_closed()))
    });
    let run = match run {
        Ok(run) => run,
        Err(refusal) => return (refusal_outcome(refusal), Task::none()),
    };
    let ticket = run.ticket();
    let task = go_on(app, run);
    (CommandOutcome::Deferred { ticket }, task)
}

/// The run that reads what an edit of `project` by `command` needs.
pub(super) fn edit_run(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    (project, needs): (ProjectId, EditNeeds),
) -> Option<Box<ReadingRun>> {
    new_run(app, command, args, (project, Reading::Edit(needs)))
}

/// A run that has read nothing; `None` when the project is closed.
fn new_run(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    (project, kind): (ProjectId, Reading),
) -> Option<Box<ReadingRun>> {
    let serving = app.call_context(()).project_documents_only;
    let waiting = app.wait_for_command(command, args);
    let docs = &app.document_state;
    let loaded = docs.project_by_id(project)?;
    Some(Box::new(ReadingRun {
        waiting,
        serving,
        kind,
        project,
        folder: loaded.dir().to_path_buf(),
        file: loaded.path.clone(),
        revision: docs.read_revision(),
        reads: SheetReads::new(fold_of(Some(loaded))),
        wait: ReadWait::default(),
    }))
}

impl ReadingRun {
    pub(super) fn ticket(&self) -> u64 {
        self.waiting.ticket
    }

    /// The request that waits, whether an agent's request was being served
    /// then, the project, its file and what was read.
    pub(super) fn into_parts(self) -> (WaitingCommand, bool, ProjectId, PathBuf, SheetReads) {
        (
            self.waiting,
            self.serving,
            self.project,
            self.file,
            self.reads,
        )
    }

    /// The refusal when the time to wait or to start again is over.
    fn still_changing(&self, docs: &DocumentState) -> Translatable {
        let project = docs.project_read(self.project, &self.file);
        match (&self.kind, project) {
            (Reading::Query(_), _) => still_changing(),
            (Reading::Edit(_), Some(project)) => {
                let read = WholeRead::of_project(project, ProjectReads::Sheets);
                not_in_time(docs, &read, Purpose::Change)
            }
            (Reading::Edit(_), None) => project_closed(),
        }
    }

    /// The refusal when the reads failed, with the reason in English.
    fn not_read(&self, why: String) -> Translatable {
        match self.kind {
            Reading::Query(_) => not_answered(why),
            Reading::Edit(_) => Translatable::new(ids::COMMAND_NEEDS_EDIT_NOT_READ).arg("why", why),
        }
    }
}

fn handle_reading_landed(app: &mut Signex, landed: ReadingLanded) -> Task<Message> {
    let ReadingLanded { ticket, step } = landed;
    let mut run = match app.agent.readings.remove(&ticket) {
        Some(ParkedQuery::Reading(run)) => run,
        // Its one step that lands here is the end of its wait.
        Some(ParkedQuery::Whole(run)) => return whole_read::wait_ended(app, run),
        Some(ParkedQuery::Work(waiting)) => return settled_work::wait_ended(app, waiting),
        Some(late @ ParkedQuery::LateWork) => {
            app.agent.readings.insert(ticket, late);
            return Task::none();
        }
        None => return Task::none(),
    };
    if matches!(step, Step::WaitEnded) && !run.wait.end() {
        // What it waited for ended first and its round runs already.
        return park(app, run, Task::none());
    }
    let taken = as_asked(app, &mut run, |app, run| take_step(app, run, step));
    match taken {
        Ok(None) => go_on(app, run),
        Ok(Some(task)) => park(app, run, task),
        Err(why) => not_done(app, run, why),
    }
}

fn reads_after_wait(app: &mut Signex) -> Task<Message> {
    let docs = &app.document_state;
    let looks_again = |query: &ParkedQuery| {
        query.is_waiting()
            || matches!(query, ParkedQuery::Whole(run)
                if whole_read::goes_on_without_its_work(docs, run))
    };
    let tickets: Vec<u64> = (app.agent.readings.iter())
        .filter(|(_, query)| looks_again(query))
        .map(|(ticket, _)| *ticket)
        .collect();
    if tickets.is_empty() {
        return Task::none();
    }
    // A board read again just now has no glyphs yet, and what goes on here
    // may write it in this same update (#4383).
    let glyphs = app.sync_board_glyphs();
    let gone_on =
        tickets
            .into_iter()
            .filter_map(|ticket| match app.agent.readings.remove(&ticket)? {
                ParkedQuery::Reading(mut run) => {
                    run.wait.end();
                    Some(go_on(app, run))
                }
                ParkedQuery::Whole(run) if run.wait.is_running() => {
                    Some(whole_read::wait_ended(app, run))
                }
                ParkedQuery::Whole(run) => Some(whole_read::start_again(app, run)),
                ParkedQuery::Work(waiting) => Some(settled_work::wait_ended(app, waiting)),
                ParkedQuery::LateWork => None,
            });
    Task::batch(std::iter::once(glyphs).chain(gone_on))
}

fn end_waits(app: &Signex) -> Task<Message> {
    let waiting = (app.agent.readings.iter()).filter(|(_, query)| query.is_waiting());
    Task::batch(waiting.map(|(ticket, _)| Task::done(wait_ended_message(*ticket))))
}

/// The next round of `run`.
fn go_on(app: &mut Signex, mut run: Box<ReadingRun>) -> Task<Message> {
    match as_asked(app, &mut run, round) {
        Ok(Round::GoesOn(task)) => park(app, run, task),
        Ok(Round::Answers(task)) => task,
        Ok(Round::Edits) => edit_on_sheets(app, run),
        Err(why) => not_done(app, run, why),
    }
}

/// End the run with the refusal `why`.
fn not_done(app: &mut Signex, run: Box<ReadingRun>, why: Translatable) -> Task<Message> {
    match run.kind {
        Reading::Query(_) => answered(&run, Err(why)),
        Reading::Edit(_) => edit_refused(app, run, why),
    }
}

pub(super) fn park(app: &mut Signex, run: Box<ReadingRun>, task: Task<Message>) -> Task<Message> {
    app.agent
        .readings
        .insert(run.waiting.ticket, ParkedQuery::Reading(run));
    task
}

/// Run `step` as the caller that sent the query.
pub(super) fn as_asked<R>(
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
    if let Some(why) = lost_choice(&app.document_state, run) {
        return Err(why);
    }
    if matches!(step, Step::WaitEnded) || start_again_if_changed(app, run)? {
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
        Step::Failed(why) => return Err(run.not_read(why)),
        Step::WaitEnded => {}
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
            FileRead::Board(path, board) => run.reads.land_board(&path, board),
        }
    }
    Ok(())
}

/// Forget what was read when it is of another state than the open documents
/// and their files are in now: another [`ReadRevision`], the project reopened
/// or in another folder, or file names that compare by another rule. Refused
/// when the project is closed, or when the time to start again is over.
fn start_again_if_changed(app: &Signex, run: &mut ReadingRun) -> Result<bool, Translatable> {
    let docs = &app.document_state;
    let project = docs.project_read(run.project, &run.file);
    let project = project.ok_or_else(project_closed)?;
    let (fold, revision) = (fold_of(Some(project)), docs.read_revision());
    let is_same_project = project.id == run.project && project.dir() == run.folder;
    if is_same_project && fold == run.reads.fold() && revision == run.revision {
        return Ok(false);
    }
    if !run.reads.is_empty() && run.wait.left(app.agent.read_wait).is_zero() {
        return Err(run.still_changing(docs));
    }
    run.project = project.id;
    run.folder = project.dir().to_path_buf();
    run.file.clone_from(&project.path);
    run.revision = revision;
    run.reads = SheetReads::new(fold);
    Ok(true)
}

/// Why the edit of `run` may not go on: its caller chose a part from an
/// earlier answer, and the project is not of one state now, or a switch or a
/// reload came since the run read (#4445). `None` for any other run.
fn lost_choice(docs: &DocumentState, run: &ReadingRun) -> Option<Translatable> {
    let waiting = &run.waiting;
    let reads = chosen_reads(waiting.command.as_str(), &waiting.args)?;
    let project = docs.project_read(run.project, &run.file)?;
    let read = WholeRead::of_project(project, reads);
    match may_work(docs, &read, Purpose::Choice) {
        Err(why) => Some(why),
        Ok(false) => Some(not_in_time(docs, &read, Purpose::Choice)),
        Ok(true) if docs.changed_on_disk_since(&read, run.revision) => {
            let read_before = ids::COMMAND_NEEDS_CHOICE_READ_BEFORE;
            let taken = (&read, run.revision);
            Some(out_of_date(docs, taken, Purpose::Choice, read_before))
        }
        Ok(true) => None,
    }
}

/// The next round. It runs in one step on the update thread, so nothing moves
/// between its checks and the open sheets an answer takes.
pub(super) fn round(app: &mut Signex, run: &mut ReadingRun) -> Result<Round, Translatable> {
    if let Some(why) = lost_choice(&app.document_state, run) {
        return Err(why);
    }
    start_again_if_changed(app, run)?;
    if let Some(task) = wait_until_settled(app, run)? {
        return Ok(Round::GoesOn(task));
    }
    if matches!(run.kind, Reading::Edit(EditNeeds::OneState)) {
        return Ok(Round::Edits);
    }
    if let Some(task) = probe_open_sheets(app, run)? {
        return Ok(Round::GoesOn(task));
    }
    let call = app.call_context(());
    let docs = &app.document_state;
    let project = docs.project_by_id(run.project).ok_or_else(project_closed)?;
    let operands = &run.waiting.args.operands.values;
    let wanted = match run.kind {
        Reading::Query(query) => (query.wants)(docs, &call, operands, project, &run.reads),
        Reading::Edit(_) => Ok(run.reads.wanted(docs, project)),
    };
    let wanted = wanted.map_err(refusal_words)?;
    if !wanted.is_empty() {
        return match read_wanted(app, run, wanted)? {
            Some(task) => Ok(Round::GoesOn(task)),
            // Each of them counts as not read now.
            None => round(app, run),
        };
    }
    let Reading::Query(query) = run.kind else {
        return Ok(Round::Edits);
    };
    let job = (query.answer)(docs, &call, operands, project, &run.reads).map_err(refusal_words)?;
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
    let (ticket, folder) = (run.waiting.ticket, run.folder.clone());
    let probe = run_job(move || probe_sheets(&folder, sheets));
    Ok(Some(Task::perform(probe, move |probed| {
        landed(ticket, probed.map_or_else(Step::Failed, Step::Probed))
    })))
}

/// Read `wanted` through the document store. A file outside the project
/// folder is not read, and says nothing about how the folder is bound.
fn read_wanted(
    app: &Signex,
    run: &mut ReadingRun,
    mut wanted: Vec<Wanted>,
) -> Result<Option<Task<Message>>, Translatable> {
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
            ReadPlace::Running => return wait_for_bind(app, run).map(Some),
            ReadPlace::Bound(root) => Some(root),
            ReadPlace::Unbound(refusal) => {
                let why = not_bound(run, needed.path(), refusal.as_ref());
                if matches!(run.kind, Reading::Query(_)) {
                    return Err(why);
                }
                // The edit says itself whether it needs those sheets.
                let (inside, outside): (Vec<_>, Vec<_>) =
                    (wanted.into_iter()).partition(|wanted| lies_under(&run.folder, wanted.path()));
                wanted = outside;
                run.reads.land_not_bound(&inside, why);
                None
            }
        };
    }
    if wanted.is_empty() {
        return Ok(None);
    }
    let reads = (wanted.into_iter())
        .map(|wanted| admitted_read(app, run, root.as_ref(), wanted))
        .collect::<Result<Vec<_>, _>>()?;
    let ticket = run.waiting.ticket;
    let is_for_edit = matches!(run.kind, Reading::Edit(_));
    let read = read_files(
        app.effect_ports.clone(),
        run.folder.clone(),
        reads,
        is_for_edit,
    );
    Ok(Some(Task::perform(read, move |read| {
        landed(ticket, Step::Read(read))
    })))
}

/// The read of `wanted` under `root`, admitted for the caller and issued.
fn admitted_read(
    app: &Signex,
    run: &ReadingRun,
    root: Option<&StoreKey>,
    wanted: Wanted,
) -> Result<WantedRead, Translatable> {
    let Some(root) = root.filter(|_| wanted.has_its_name()) else {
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
            refused => run.not_read(refused.to_string()),
        })?;
    Ok(WantedRead { wanted, issued })
}

/// Wait while a branch switch or a reload of an open document runs; `None`
/// when the open documents and the files are of one state.
fn wait_until_settled(
    app: &Signex,
    run: &mut ReadingRun,
) -> Result<Option<Task<Message>>, Translatable> {
    let docs = &app.document_state;
    let project = docs.project_by_id(run.project).ok_or_else(project_closed)?;
    let may_go_on = match run.kind {
        Reading::Query(query) => may_read(docs.settled(project, query.reads), &run.folder),
        Reading::Edit(_) => docs.may_edit_by_sheets(project),
    };
    if may_go_on? {
        return Ok(None);
    }
    let too_long = run.still_changing(docs);
    wait(app, run, too_long).map(Some)
}

/// Wait until the project folder is bound where it is.
fn wait_for_bind(app: &Signex, run: &mut ReadingRun) -> Result<Task<Message>, Translatable> {
    let too_long = about_folder(run, ids::COMMAND_NEEDS_READ_STILL_BINDING);
    wait(app, run, too_long)
}

/// Wait until [`Signex::reads_after_wait`] or the end of the run's limit;
/// refused with `too_long` once that is over. What was read before a wait is
/// forgotten: the files may be others after it.
fn wait(
    app: &Signex,
    run: &mut ReadingRun,
    too_long: Translatable,
) -> Result<Task<Message>, Translatable> {
    let ended = wait_ended_message(run.waiting.ticket);
    let timer = run.wait.start(app.agent.read_wait, ended).ok_or(too_long)?;
    run.reads = SheetReads::new(run.reads.fold());
    Ok(timer)
}

/// The time the query on `ticket` may wait is over.
pub(super) fn wait_ended_message(ticket: u64) -> Message {
    landed(ticket, Step::WaitEnded)
}

fn landed(ticket: u64, step: Step) -> Message {
    Message::Agent(AgentMsg::ReadingLanded(Box::new(ReadingLanded {
        ticket,
        step,
    })))
}

/// End the run with `answer`, as a message of its own: the request it
/// answers may still be on its way to waiting.
fn answered(run: &ReadingRun, answer: Result<Value, Translatable>) -> Task<Message> {
    let (waiting, document) = (run.waiting.clone(), run.file.clone());
    Task::done(query_answered(waiting, document, answer))
}

pub(super) fn query_answered(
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
        QueryRefusal::Rules(refusal) => not_answered(rule_refusal(refusal)),
    }
}

fn not_answered(why: String) -> Translatable {
    Translatable::new(ids::COMMAND_NEEDS_READ_NOT_ANSWERED).arg("why", why)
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
    reason
        .arg("file", file.display().to_string())
        .arg("word", UnreadReason::FolderNotBound.as_str())
}

fn about_folder(run: &ReadingRun, id: signex_i18n_ids::MessageId) -> Translatable {
    Translatable::new(id).arg("folder", run.folder.display().to_string())
}
