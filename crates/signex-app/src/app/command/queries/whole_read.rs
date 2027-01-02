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
//! checkout holds the landing of its work, so it always waits for that. A
//! command that changes documents by what it read goes through [`change`] and
//! is checked the same way before its first change; a checkout may refuse the
//! landing of its work instead, which answers its caller. A command that
//! carries a choice from an earlier answer has a row in [`CHOSEN_BEFORE`] and
//! goes through [`change_chosen`], which refuses it where another one waits or
//! starts again. An [`edit`] at a point or a pin waits, and is refused once a
//! switch changed the branch.

use iced::Task;

use super::read_wait::{
    ParkedQuery, Purpose, ReadWait, may_read, may_work, not_in_time, out_of_date, project_closed,
    still_changing,
};
use super::reading::{query_answered, wait_ended_message};
use super::shell_queries::ShellQueryHandler;
use crate::app::agent::{WaitingCommand, waiting_on};
use crate::app::command::operand_handlers::OperandHandler;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, Ran};
use crate::app::notebook_project::{because, refusal};
use crate::app::state::DocumentState;
use crate::app::state::command_registry::ShellQuery;
use crate::app::state::reads::{ProjectReads, ProjectTaken, ReadRevision, ReadScope, WholeRead};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use signex_i18n_ids::{Translatable, ids};

/// The commands whose operands carry a choice from an earlier answer (the ids
/// of differences, the designator of a part, the names of rooms), with what
/// each reads. One with an operand here carries the choice only when that is
/// given. [`chosen_reads`] reads it, also after the person's Allow.
const CHOSEN_BEFORE: [(&str, Option<&str>, ProjectReads); 5] = [
    (
        "apply_board_schematic_differences",
        None,
        ProjectReads::SheetsAndBoards,
    ),
    (
        "create_rooms_from_sheets",
        Some("rooms"),
        ProjectReads::SheetsAndBoards,
    ),
    ("project_set_variant_alternate", None, ProjectReads::Sheets),
    ("project_set_variant_fit", None, ProjectReads::Sheets),
    ("project_set_variant_override", None, ProjectReads::Sheets),
];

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
    /// It changes documents of the project once its work landed; the step
    /// that lands it asks [`Signex::read_again_if_changed`] first.
    Change,
    /// [`Self::Change`] by what the caller chose from an earlier answer. A
    /// new state gives the choice another meaning, so it neither waits nor
    /// starts again: it is refused.
    Choice,
    /// [`Self::Change`] at a point or a pin its caller read before. It waits,
    /// and is refused once the branch changed.
    Place,
}

impl Asks {
    /// `None` for a query.
    fn purpose(self) -> Option<Purpose> {
        match self {
            Self::Answer => None,
            Self::Files(_) => Some(Purpose::Export),
            Self::Change => Some(Purpose::Change),
            Self::Choice => Some(Purpose::Choice),
            Self::Place => Some(Purpose::Place),
        }
    }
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

/// Run `run` of the command `id`, which changes documents by what it read of
/// the project, waiting first while that project changes. It reads off the UI
/// thread and makes its change in the step that ends it. `later` are the
/// arguments a run that waited or starts again has: those of `args`, with the
/// document named that they stand for now.
pub(crate) fn change(
    app: &mut Signex,
    id: &str,
    (args, later): (&CommandArgs, &CommandArgs),
    reads: ProjectReads,
    run: OperandHandler,
) -> Ran {
    match read_named(app, later, reads) {
        Some(read) => change_over(app, id, (args, later), read, run),
        None => run(app, args),
    }
}

/// [`change`] for a run that chose its project itself: it goes by `read`.
pub(crate) fn change_over(
    app: &mut Signex,
    id: &str,
    (args, later): (&CommandArgs, &CommandArgs),
    read: WholeRead,
    run: OperandHandler,
) -> Ran {
    let command = match AppCommandId::new(id) {
        Ok(command) => command,
        Err(reason) => return refusal(because(reason)),
    };
    ask_over(app, (&command, later), read, Asks::Change, |app| {
        run(app, args)
    })
}

/// Whether [`change_over`] would run over `read` now: no wait, no refusal.
pub(crate) fn may_change_now(app: &Signex, read: &WholeRead) -> bool {
    matches!(may_start(&app.document_state, read, Asks::Change), Ok(true))
}

/// What the command `id` reads, when `args` carry a choice from an earlier
/// answer by [`CHOSEN_BEFORE`]; `None` for any other command.
pub(crate) fn chosen_reads(id: &str, args: &CommandArgs) -> Option<ProjectReads> {
    let is_given = |name: &str| match args.operand(name) {
        Some(OperandValue::Text(text)) => !text.trim().is_empty(),
        given => given.is_some(),
    };
    let (_, operand, reads) = CHOSEN_BEFORE.iter().find(|(command, ..)| *command == id)?;
    operand.is_none_or(is_given).then_some(*reads)
}

/// Run `run` as [`change`] does, for a command of [`CHOSEN_BEFORE`]. It is
/// refused while its project changes, and when that changed before the change
/// is made. A command with no row there does not run.
pub(crate) fn change_chosen(
    app: &mut Signex,
    id: &str,
    args: &CommandArgs,
    run: OperandHandler,
) -> Ran {
    match chosen_reads(id, args) {
        Some(reads) => run_over(app, id, args, (reads, Asks::Choice), run),
        None => refusal(because(format!("`{id}` has no row in `CHOSEN_BEFORE`"))),
    }
}

/// Run `start`, an edit that joins the sheets `read` stands for: as
/// [`change_over`] does, or as [`change_chosen`] for a [`Purpose::Choice`]. One
/// for a [`Purpose::Place`] waits, and is refused once the branch changed.
pub(crate) fn edit(
    app: &mut Signex,
    call: (&AppCommandId, &CommandArgs),
    read: WholeRead,
    purpose: Purpose,
    start: impl FnOnce(&mut Signex) -> Ran,
) -> Ran {
    let asks = match purpose {
        Purpose::Choice => Asks::Choice,
        Purpose::Place => Asks::Place,
        Purpose::Change | Purpose::Export => Asks::Change,
    };
    ask_over(app, call, read, asks, start)
}

/// The refusal of an edit by what was `taken` for it, which does not hold.
pub(crate) fn edit_taken_before(
    docs: &DocumentState,
    taken: &ProjectTaken,
    purpose: Purpose,
) -> Translatable {
    let read_before = match purpose {
        Purpose::Choice | Purpose::Place => ids::COMMAND_NEEDS_CHOICE_READ_BEFORE,
        Purpose::Change | Purpose::Export => ids::COMMAND_NEEDS_CHANGE_READ_BEFORE,
    };
    out_of_date(docs, (&taken.read, taken.taken_at()), purpose, read_before)
}

/// The refusal of an edit whose caller chose an item, a point or a pin by the
/// branch before the one there is now; `read` was taken for it at `taken_at`.
/// `None` for any other edit, and while no switch changed files since.
pub(crate) fn edit_of_another_branch(
    docs: &DocumentState,
    (read, taken_at): (&WholeRead, ReadRevision),
    purpose: Purpose,
) -> Option<Translatable> {
    let read_before = match purpose {
        Purpose::Choice => ids::COMMAND_NEEDS_CHOICE_READ_BEFORE,
        Purpose::Place => ids::COMMAND_NEEDS_PLACE_READ_BEFORE,
        Purpose::Change | Purpose::Export => return None,
    };
    if !docs.branch_changed_since(taken_at) {
        return None;
    }
    Some(out_of_date(docs, (read, taken_at), purpose, read_before))
}

/// Whether the command running now waited, and a switch changed files since its
/// caller asked: what the caller agreed to replace may be another file.
pub(crate) fn branch_changed_since_asked(app: &Signex) -> bool {
    let asked_at = app.agent.rerun_asked_at;
    asked_at.is_some_and(|asked_at| app.document_state.branch_changed_since(asked_at))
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

fn ask_over(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    read: WholeRead,
    asks: Asks,
    run_now: impl FnOnce(&mut Signex) -> Ran,
) -> Ran {
    match may_start(&app.document_state, &read, asks) {
        Ok(true) => {}
        // No wait makes an earlier choice, or a point of the branch before,
        // one of the project as it will be.
        Ok(false)
            if asks == Asks::Choice
                || (asks == Asks::Place && app.document_state.is_behind_a_switch(&read)) =>
        {
            let reason = not_in_time(&app.document_state, &read, Purpose::Choice);
            return (CommandOutcome::Disabled { reason }, Task::none());
        }
        Ok(false) => {
            let waiting = app.wait_for_command(command, args);
            let run = new_run(app, waiting, read, asks);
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
        // The work it started holds the ticket: a second one would be lost.
        let waiting = waiting_on(app, *ticket, command, args);
        let mut run = new_run(app, waiting, read, asks);
        run.is_working = true;
        park(app, run);
    }
    (outcome, task)
}

/// What the document `args` names stands for. `None` when it names none: the
/// query then says so itself.
pub(crate) fn read_named(
    app: &Signex,
    args: &CommandArgs,
    reads: ProjectReads,
) -> Option<WholeRead> {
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
    if let Some(purpose) = asks.purpose() {
        return may_work(docs, read, purpose);
    }
    let settled = docs.whole_read_settled(read).ok_or_else(project_closed)?;
    may_read(settled, read.folder())
}

/// The refusal of `run` when its time to wait or start again is over.
fn too_late(docs: &DocumentState, run: &WholeRun) -> Translatable {
    match run.asks.purpose() {
        None => still_changing(),
        Some(purpose) => not_in_time(docs, &run.read, purpose),
    }
}

/// A run of the state the project is in now, which `waiting` is the request
/// of.
fn new_run(app: &Signex, waiting: WaitingCommand, read: WholeRead, asks: Asks) -> Box<WholeRun> {
    let revision = app.document_state.read_revision();
    Box::new(WholeRun {
        asks,
        waiting,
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
        Asks::Files(_) | Asks::Change | Asks::Choice | Asks::Place => {
            docs.still_holds(&run.read, run.revision)
        }
    };
    if counts {
        return None;
    }
    run.is_working = false;
    if run.asks == Asks::Choice {
        let read_before = ids::COMMAND_NEEDS_CHOICE_READ_BEFORE;
        let taken = (&run.read, run.revision);
        let why = out_of_date(docs, taken, Purpose::Choice, read_before);
        return Some(refused(app, *run, why));
    }
    Some(start_again(app, run))
}

/// Why `run` may not go on, whatever its time: what its caller chose is of the
/// branch before.
fn left_its_branch(docs: &DocumentState, run: &WholeRun) -> Option<Translatable> {
    edit_of_another_branch(docs, (&run.read, run.revision), run.asks.purpose()?)
}

/// What `run` read does not count: it reads again while it has time left.
pub(super) fn start_again(app: &mut Signex, mut run: Box<WholeRun>) -> Task<Message> {
    run.wait.end();
    if let Some(why) = left_its_branch(&app.document_state, &run) {
        return refused(app, *run, why);
    }
    if run.wait.left(app.agent.read_wait).is_zero() {
        let why = too_late(&app.document_state, &run);
        return refused(app, *run, why);
    }
    go_on(app, run)
}

/// The timer of `run` ended, or what it waited for.
pub(super) fn wait_ended(app: &mut Signex, mut run: Box<WholeRun>) -> Task<Message> {
    if run.wait.end() {
        return match left_its_branch(&app.document_state, &run) {
            Some(why) => refused(app, *run, why),
            None => go_on(app, run),
        };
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
    let project = app.document_state.project_of_read(&read).map(|of| of.id);
    let outer_project = std::mem::replace(&mut app.agent.rerun_project, project);
    let (task, next) = app.rerun_waiting(waiting, read.file(), serving);
    app.agent.rerun_asked_at = outer;
    app.agent.rerun_project = outer_project;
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
