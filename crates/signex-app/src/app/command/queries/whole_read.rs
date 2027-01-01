//! A query of the shell that reads its project in one go, open documents from
//! memory and files from disk (#4445): its answer is of one state of the
//! project. It starts once no branch switch and no reload of an open document
//! runs. What its work brings counts only while the state it was read in
//! still holds (`DocumentState::accepts`); else the query runs again from its
//! operands. One time limit holds for its waits and new starts, and it is
//! refused when that is over or an open document stays behind the files.
//!
//! Work that a branch switch passed over never counts, and may never land: a
//! checkout drops what it does not hold. So the query goes on when the switch
//! ends ([`goes_on_without_its_work`]) and does not wait for that work, which
//! is dropped if it does land. A query is kept with a timer or with work that
//! no switch passed over, never with neither.
//!
//! The row of the query says what it reads (`ShellQuery::reads`), and
//! `run_query` and the landing of its work go through here, so its handler
//! has nothing to check.
//!
//! The export of a command reads the same way and goes through [`export`].
//! It is refused in its own words. One that writes in a later step than it
//! reads in asks [`Signex::read_again_if_changed`] before its first file; the
//! checkout holds the landing of its work, so it always waits for that.

use iced::Task;

use super::read_wait::{
    ParkedQuery, ReadWait, may_export, may_read, not_exported_in_time, project_closed,
    still_changing,
};
use super::reading::{query_answered, wait_ended_message};
use super::shell_queries::ShellQueryHandler;
use crate::app::agent::WaitingCommand;
use crate::app::command::operand_handlers::OperandHandler;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, Ran};
use crate::app::notebook_project::{because, refusal};
use crate::app::state::DocumentState;
use crate::app::state::command_registry::ShellQuery;
use crate::app::state::reads::{ProjectReads, ReadRevision, ReadScope, WholeRead};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use signex_i18n_ids::Translatable;

/// When an export writes the files it made from its project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Writes {
    /// It takes all it reads in the step it starts in, and nothing it takes
    /// later is of the project.
    AtOnce,
    /// Once its work landed; the step that lands it asks
    /// [`Signex::read_again_if_changed`] first.
    Later,
}

/// What a run is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asks {
    Answer,
    Files(Writes),
}

/// Such a query between its request and its answer.
pub(crate) struct WholeRun {
    asks: Asks,
    waiting: WaitingCommand,
    /// Whether an agent's request was being served when it was asked.
    serving: bool,
    read: WholeRead,
    /// The state its caller asked in, kept over every new start.
    asked_at: ReadRevision,
    /// The state its work started in.
    revision: ReadRevision,
    /// Whether work it started has not landed.
    is_working: bool,
    pub(super) wait: ReadWait,
}

impl Signex {
    /// The work of the query on `ticket` landed. `Some`: what it read is not
    /// of the state the project is in now, so it is not answered; the task
    /// goes on with the query. `None`: it may be answered, as may every
    /// request that is no such query.
    pub(crate) fn read_again_if_changed(&mut self, ticket: u64) -> Option<Task<Message>> {
        read_again_if_changed(self, ticket)
    }
}

/// Answer `command` by `query`, waiting first while its project changes.
pub(super) fn ask(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    query: ShellQuery<ShellQueryHandler>,
) -> Ran {
    let read = (query.reads).and_then(|reads| read_named(app, args, reads));
    let Some(read) = read else {
        return (query.answer)(app, command, args);
    };
    ask_over(app, (command, args), read, Asks::Answer, |app| {
        (query.answer)(app, command, args)
    })
}

/// Run the export `run` of the command `id`, waiting first while the project
/// of the document `args` names changes. `reads` are the open documents it
/// joins with files.
pub(crate) fn export(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
    (reads, writes): (ProjectReads, Writes),
    run: OperandHandler,
) -> Ran {
    run_over(app, id, args, (reads, Asks::Files(writes)), run)
}

/// Answer the command `id`, no query of the shell, by `run`, which reads its
/// project as one does.
pub(crate) fn answer(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
    reads: ProjectReads,
    run: OperandHandler,
) -> Ran {
    run_over(app, id, args, (reads, Asks::Answer), run)
}

fn run_over(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
    (reads, asks): (ProjectReads, Asks),
    run: OperandHandler,
) -> Ran {
    let Some(read) = read_named(app, args, reads) else {
        return run(app, args);
    };
    let command = match AppCommandId::new(id) {
        Ok(command) => command,
        Err(reason) => return refusal(because(reason)),
    };
    // The run is kept with the operands as given, for its next start.
    let lapsed = (matches!(asks, Asks::Files(_)) && branch_changed_since_asked(app))
        .then(|| args.without_replacing());
    ask_over(app, (&command, args), read, asks, |app| {
        run(app, lapsed.as_ref().unwrap_or(args))
    })
}

/// Whether the command running now waited, and a switch changed files since its
/// caller asked: what the caller agreed to replace may be another file.
fn branch_changed_since_asked(app: &Signex) -> bool {
    let asked_at = app.agent.rerun_asked_at;
    asked_at.is_some_and(|asked_at| app.document_state.branch_changed_since(asked_at))
}

fn ask_over(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    read: WholeRead,
    asks: Asks,
    run_now: impl FnOnce(&mut Signex) -> Ran,
) -> Ran {
    match may_start(&app.document_state, &read, asks) {
        Ok(true) => {}
        Ok(false) => {
            let run = new_run(app, (command, args), read, asks);
            let ticket = run.waiting.ticket;
            return (CommandOutcome::Deferred { ticket }, go_on(app, run));
        }
        Err(reason) => return (CommandOutcome::Disabled { reason }, Task::none()),
    }
    let (outcome, task) = run_now(app);
    // An answer given at once was read in this one step: nothing landed in it.
    if asks != Asks::Files(Writes::AtOnce)
        && let CommandOutcome::Deferred { ticket } = &outcome
    {
        let mut run = new_run(app, (command, args), read, asks);
        run.waiting.ticket = *ticket;
        run.is_working = true;
        park(app, run);
    }
    (outcome, task)
}

/// What the document `args` names stands for. `None` when it names none: the
/// query then says so itself.
fn read_named(app: &Signex, args: &CommandArgs, reads: ProjectReads) -> Option<WholeRead> {
    let Some(OperandValue::Document(named)) = args.operand("document") else {
        return None;
    };
    let entry = app.resolve_document_target(named).ok()?;
    let scope = match app.document_state.project_of_entry(&entry) {
        Ok(project) => ReadScope::Project {
            id: project.id,
            file: project.path.clone(),
        },
        Err(_) => ReadScope::Sheet(entry.path?),
    };
    Some(WholeRead { scope, reads })
}

fn may_start(docs: &DocumentState, read: &WholeRead, asks: Asks) -> Result<bool, Translatable> {
    if asks != Asks::Answer {
        return may_export(docs, read);
    }
    let settled = docs.whole_read_settled(read).ok_or_else(project_closed)?;
    may_read(settled, read.folder())
}

/// The refusal of `run` when its time to wait or start again is over.
fn too_late(docs: &DocumentState, run: &WholeRun) -> Translatable {
    match run.asks {
        Asks::Answer => still_changing(),
        Asks::Files(_) => not_exported_in_time(docs, &run.read),
    }
}

/// A run of the state the project is in now, on a ticket of its own and for
/// the caller of this step.
fn new_run(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    read: WholeRead,
    asks: Asks,
) -> Box<WholeRun> {
    let revision = app.document_state.read_revision();
    Box::new(WholeRun {
        asks,
        waiting: app.wait_for_command(command, args),
        serving: app.call_context(()).project_documents_only,
        read,
        asked_at: app.agent.rerun_asked_at.unwrap_or(revision),
        revision,
        is_working: false,
        wait: ReadWait::default(),
    })
}

fn park(app: &mut Signex, run: Box<WholeRun>) {
    let ticket = run.waiting.ticket;
    app.agent.readings.insert(ticket, ParkedQuery::Whole(run));
}

fn read_again_if_changed(app: &mut Signex, ticket: u64) -> Option<Task<Message>> {
    let mut run = match app.agent.readings.remove(&ticket)? {
        ParkedQuery::Whole(run) => run,
        parked @ (ParkedQuery::Reading(_) | ParkedQuery::Work(_)) => {
            app.agent.readings.insert(ticket, parked);
            return None;
        }
        // The query went on without it.
        ParkedQuery::LateWork => return Some(Task::none()),
    };
    let docs = &app.document_state;
    let counts = match run.asks {
        Asks::Answer => docs.accepts(&run.read, run.revision),
        Asks::Files(_) => docs.still_holds(&run.read, run.revision),
    };
    if counts {
        return None;
    }
    run.is_working = false;
    Some(start_again(app, run))
}

/// What `run` read does not count: it reads again while it has time left.
pub(super) fn start_again(app: &mut Signex, mut run: Box<WholeRun>) -> Task<Message> {
    run.wait.end();
    if run.wait.left(app.agent.read_wait).is_zero() {
        let why = too_late(&app.document_state, &run);
        return refused(app, *run, why);
    }
    go_on(app, run)
}

/// The timer of `run` ended, or what it waited for.
pub(super) fn wait_ended(app: &mut Signex, mut run: Box<WholeRun>) -> Task<Message> {
    if run.wait.end() {
        return go_on(app, run);
    }
    // What it waited for ended first and its work runs already.
    park(app, run);
    Task::none()
}

/// Whether `run` does not wait for the work it started: a branch switch
/// passed over it. The work of an export lands after the checkout, and until
/// then it may hold the one place such exports have.
pub(super) fn goes_on_without_its_work(docs: &DocumentState, run: &WholeRun) -> bool {
    run.is_working && run.asks == Asks::Answer && docs.switched_since(run.revision)
}

/// Run the query of `run` again once it may read, or wait until then.
fn go_on(app: &mut Signex, mut run: Box<WholeRun>) -> Task<Message> {
    match may_start(&app.document_state, &run.read, run.asks) {
        Ok(true) => ask_again(app, *run),
        Ok(false) => {
            let ended = wait_ended_message(run.waiting.ticket);
            let Some(timer) = run.wait.start(app.agent.read_wait, ended) else {
                let why = too_late(&app.document_state, &run);
                return refused(app, *run, why);
            };
            park(app, run);
            timer
        }
        Err(why) => refused(app, *run, why),
    }
}

/// Run the query from its operands, as the caller that sent it. A run that
/// waits for its work keeps what is left of the time of this one.
fn ask_again(app: &mut Signex, run: WholeRun) -> Task<Message> {
    let WholeRun {
        waiting,
        serving,
        read,
        asked_at,
        is_working,
        wait,
        ..
    } = run;
    let ticket = waiting.ticket;
    let outer = app.agent.rerun_asked_at.replace(asked_at);
    let (task, next) = app.rerun_waiting(waiting, read.file(), serving);
    app.agent.rerun_asked_at = outer;
    if is_working {
        app.agent.readings.insert(ticket, ParkedQuery::LateWork);
    }
    let next = next.and_then(|ticket| app.agent.readings.get_mut(&ticket));
    if let Some(ParkedQuery::Whole(again)) = next {
        again.wait = wait;
    }
    task
}

/// End `run` with a refusal, as a message of its own: the request it answers
/// may still be on its way to waiting. One that started its work waits since
/// an earlier step, so it is answered here and its work dropped later.
fn refused(app: &mut Signex, run: WholeRun, why: Translatable) -> Task<Message> {
    if run.is_working {
        let ticket = run.waiting.ticket;
        app.refuse_waiting(ticket, run.waiting.command.as_str(), why);
        app.agent.readings.insert(ticket, ParkedQuery::LateWork);
        return Task::none();
    }
    let file = run.read.file().to_path_buf();
    Task::done(query_answered(run.waiting, file, Err(why)))
}
