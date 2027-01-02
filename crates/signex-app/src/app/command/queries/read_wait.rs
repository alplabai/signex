//! What the queries and exports that wait for their project share: the wait
//! with its one time limit, and the reasons one is refused while the open
//! documents and the files are not of one state.

use std::path::Path;
use std::time::Duration;

use iced::Task;
use signex_i18n_ids::{MessageId, Translatable, ids};

use super::reading::ReadingRun;
use super::settled_work::WaitingWork;
use super::whole_read::WholeRun;
use crate::app::Message;
use crate::app::state::DocumentState;
use crate::app::state::reads::{ReadRevision, Settled, WholeRead};
use crate::io_ports::TimeLimit;

/// What is kept in `AgentState::readings` until its next step lands.
pub(crate) enum ParkedQuery {
    /// It reads its files in rounds, through the document store.
    Reading(Box<ReadingRun>),
    /// The shell reads its whole project in one go, for a query or for the
    /// export of a command.
    Whole(Box<WholeRun>),
    /// An export of the window, an Export Job run or the read for the list of
    /// a dialog that has not started.
    Work(Box<WaitingWork>),
    /// Work of a [`Self::Whole`] query that went on, or was refused, without
    /// it: what it brings is dropped when it lands.
    LateWork,
}

impl ParkedQuery {
    pub(super) fn is_waiting(&self) -> bool {
        match self {
            Self::Reading(run) => run.wait.is_running(),
            Self::Whole(run) => run.wait.is_running(),
            Self::Work(waiting) => waiting.wait.is_running(),
            Self::LateWork => false,
        }
    }
}

/// The waits of one query or export. One time limit holds for all of them and
/// for its new starts.
#[derive(Default)]
pub(super) struct ReadWait {
    /// Counted from the first time it waited or started again.
    limit: Option<TimeLimit>,
    /// The timer of the wait it is in now, stopped when the wait ends.
    timer: Option<iced::task::Handle>,
}

impl ReadWait {
    /// A wait within `limit`, when that began already.
    pub(super) fn within(limit: Option<TimeLimit>) -> Self {
        Self { limit, timer: None }
    }

    /// The limit, once it began.
    pub(super) fn limit(&self) -> Option<TimeLimit> {
        self.limit
    }

    /// What is left of the `longest` time (`AgentState::read_wait`), which
    /// begins with the first call.
    pub(super) fn left(&mut self, longest: Duration) -> Duration {
        self.limit
            .get_or_insert_with(|| TimeLimit::starting(longest))
            .left()
    }

    /// Wait until [`Self::end`]; `ended` comes when the time is over first.
    /// `None` when it is over already.
    pub(super) fn start(&mut self, longest: Duration, ended: Message) -> Option<Task<Message>> {
        let left = self.left(longest);
        if left.is_zero() {
            return None;
        }
        let (timer, handle) =
            Task::perform(crate::io_ports::sleep(left), move |()| ended).abortable();
        self.timer = Some(handle.abort_on_drop());
        Some(timer)
    }

    pub(super) fn is_running(&self) -> bool {
        self.timer.is_some()
    }

    /// End the wait; whether one ran.
    pub(super) fn end(&mut self) -> bool {
        self.timer.take().is_some()
    }
}

/// The refusal of a query whose time to wait or start again is over.
pub(super) fn still_changing() -> Translatable {
    Translatable::new(ids::COMMAND_NEEDS_READ_STILL_CHANGING)
}

pub(super) fn project_closed() -> Translatable {
    Translatable::new(ids::COMMAND_NEEDS_READ_PROJECT_CLOSED)
}

/// Whether a query over the files in `folder` may read now: `false` when it
/// has to wait first, refused when waiting does not help.
pub(super) fn may_read(settled: Settled, folder: &Path) -> Result<bool, Translatable> {
    let behind_files = ids::COMMAND_NEEDS_READ_BEHIND_FILES;
    let behind_switch = ids::COMMAND_NEEDS_READ_SHEET_BEHIND_SWITCH;
    settled.may_go_on(folder, behind_files, behind_switch)
}

/// What work does with the project it read. Its refusals say that this did
/// not happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// It writes files made from the project.
    Export,
    /// It changes documents of the project.
    Change,
    /// It changes documents by what its caller chose from an earlier answer,
    /// so a refusal also says to check again.
    Choice,
    /// It changes documents at a point or a pin its caller read before. Its
    /// refusals are those of [`Self::Choice`].
    Place,
}

/// [`may_read`] for work over `read` that is not a query: its refusals say
/// that nothing was written or changed, and name the document concerned.
pub(super) fn may_work(
    docs: &DocumentState,
    read: &WholeRead,
    purpose: Purpose,
) -> Result<bool, Translatable> {
    let (export, change, choice, file) = match docs.whole_read_settled(read) {
        Some(Settled::Yes) => return Ok(true),
        Some(Settled::NotYet) => return Ok(false),
        Some(Settled::SheetBehindSwitch(document)) => (
            ids::COMMAND_NEEDS_EXPORT_SHEET_BEHIND_SWITCH,
            ids::COMMAND_NEEDS_CHANGE_SHEET_BEHIND_SWITCH,
            ids::COMMAND_NEEDS_CHOICE_SHEET_BEHIND_SWITCH,
            document,
        ),
        Some(Settled::BehindItsFiles) => (
            ids::COMMAND_NEEDS_EXPORT_BEHIND_FILES,
            ids::COMMAND_NEEDS_CHANGE_BEHIND_FILES,
            ids::COMMAND_NEEDS_CHOICE_BEHIND_FILES,
            read.file().to_path_buf(),
        ),
        None => (
            ids::COMMAND_NEEDS_EXPORT_PROJECT_CLOSED,
            ids::COMMAND_NEEDS_CHANGE_PROJECT_CLOSED,
            ids::COMMAND_NEEDS_CHANGE_PROJECT_CLOSED,
            read.file().to_path_buf(),
        ),
    };
    let id = match purpose {
        Purpose::Export => export,
        Purpose::Change => change,
        Purpose::Choice | Purpose::Place => choice,
    };
    Err(naming(id, &file))
}

/// The refusal of a change by what `read` took at `taken_at`, which no longer
/// holds. `read_before` is the text for a project that is of one state again.
pub(super) fn out_of_date(
    docs: &DocumentState,
    (read, taken_at): (&WholeRead, ReadRevision),
    purpose: Purpose,
    read_before: MessageId,
) -> Translatable {
    match may_work(docs, read, purpose) {
        Err(why) => why,
        Ok(false) => not_in_time(docs, read, purpose),
        Ok(true) => naming(read_before, &docs.read_again_since(read, taken_at)),
    }
}

/// The refusal of such work over `read` whose time to wait or start again is
/// over.
pub(super) fn not_in_time(
    docs: &DocumentState,
    read: &WholeRead,
    purpose: Purpose,
) -> Translatable {
    let id = match purpose {
        Purpose::Export => ids::COMMAND_NEEDS_EXPORT_STILL_CHANGING,
        Purpose::Change => ids::COMMAND_NEEDS_CHANGE_STILL_CHANGING,
        Purpose::Choice | Purpose::Place => ids::COMMAND_NEEDS_CHOICE_STILL_CHANGING,
    };
    naming(id, &docs.waited_for(read))
}

/// The refusal `id`, with the document `file` it is about.
fn naming(id: MessageId, file: &Path) -> Translatable {
    Translatable::new(id).arg("file", file.display().to_string())
}
