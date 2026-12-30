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

use iced::Task;

use super::read_wait::{ParkedQuery, ReadWait, may_read, project_closed, still_changing};
use super::reading::{query_answered, wait_ended_message};
use super::shell_queries::ShellQueryHandler;
use crate::app::agent::WaitingCommand;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, Ran};
use crate::app::state::DocumentState;
use crate::app::state::command_registry::ShellQuery;
use crate::app::state::reads::{ProjectReads, ReadRevision, ReadScope, WholeRead};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use signex_i18n_ids::Translatable;

/// Such a query between its request and its answer.
pub(crate) struct WholeRun {
    waiting: WaitingCommand,
    /// Whether an agent's request was being served when it was asked.
    serving: bool,
    read: WholeRead,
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
    match may_start(&app.document_state, &read) {
        Ok(true) => {}
        Ok(false) => {
            let run = new_run(app, command, args, read);
            let ticket = run.waiting.ticket;
            return (CommandOutcome::Deferred { ticket }, go_on(app, run));
        }
        Err(reason) => return (CommandOutcome::Disabled { reason }, Task::none()),
    }
    let (outcome, task) = (query.answer)(app, command, args);
    // An answer given at once was read in this one step: nothing landed in it.
    if let CommandOutcome::Deferred { ticket } = &outcome {
        let mut run = new_run(app, command, args, read);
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

fn may_start(docs: &DocumentState, read: &WholeRead) -> Result<bool, Translatable> {
    let settled = docs.whole_read_settled(read).ok_or_else(project_closed)?;
    may_read(settled, read.folder())
}

/// A run of the state the project is in now, on a ticket of its own and for
/// the caller of this step.
fn new_run(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    read: WholeRead,
) -> Box<WholeRun> {
    Box::new(WholeRun {
        waiting: app.wait_for_command(command, args),
        serving: app.call_context(()).project_documents_only,
        read,
        revision: app.document_state.read_revision(),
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
        reading @ ParkedQuery::Reading(_) => {
            app.agent.readings.insert(ticket, reading);
            return None;
        }
        // The query went on without it.
        ParkedQuery::LateWork => return Some(Task::none()),
    };
    if app.document_state.accepts(&run.read, run.revision) {
        return None;
    }
    run.is_working = false;
    Some(start_again(app, run))
}

/// What `run` read does not count: it reads again while it has time left.
pub(super) fn start_again(app: &mut Signex, mut run: Box<WholeRun>) -> Task<Message> {
    run.wait.end();
    if run.wait.left(app.agent.read_wait).is_zero() {
        return refused(app, *run, still_changing());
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
/// passed over it.
pub(super) fn goes_on_without_its_work(docs: &DocumentState, run: &WholeRun) -> bool {
    run.is_working && docs.switched_since(run.revision)
}

/// Run the query of `run` again once it may read, or wait until then.
fn go_on(app: &mut Signex, mut run: Box<WholeRun>) -> Task<Message> {
    match may_start(&app.document_state, &run.read) {
        Ok(true) => ask_again(app, *run),
        Ok(false) => {
            let ended = wait_ended_message(run.waiting.ticket);
            let Some(timer) = run.wait.start(app.agent.read_wait, ended) else {
                return refused(app, *run, still_changing());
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
        is_working,
        wait,
        ..
    } = run;
    let ticket = waiting.ticket;
    let (task, next) = app.rerun_waiting(waiting, read.file(), serving);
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
