//! The ordered per-project queue of journal lines (#2253). `update` only puts
//! a line on it, stamped by admission for the project instance it belongs to
//! (IO grant series S4); one task per project instance at a time performs
//! what is waiting through the `JournalSink` port, off the update thread, in
//! the order the events happened. Two projects in one folder have a queue
//! each, so neither's lines, stamps or close wait on the other's. What the
//! task reports comes back as `AgentMsg::JournalDrained`; the admission
//! queue's failure reaches Messages once until it writes again
//! (`newly_failing`). A project's close takes what has not started and
//! waits for what has (`take_project`, `close_flush`), as the quit path does
//! for every project (`take_for_quit`). See `docs/AGENT_JOURNALS.md`,
//! "Writing".

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::time::Duration;

use iced::Task;
use signex_commands::admission::Subject;
use signex_io::{Lost, Reply};

use super::append::Journal;
use super::enqueue::Unstamped;
use super::said::{UNCONFIRMED, said_of_outcome, unconfirmed};
use crate::app::Message;
use crate::app::ProjectId;
use crate::app::agent::AgentMsg;
use crate::app::core::ports::effect::{EffectResult, InstalledPorts, Issued, perform};

/// How long the quit path waits for a write in flight.
pub(crate) const QUIT_WAIT: Duration = Duration::from_secs(10);

/// How long a project's close waits for its writes in flight before its
/// folder is released.
pub(crate) const CLOSE_WAIT: Duration = Duration::from_secs(10);

/// How long one append may go unanswered by the journal sink.
const APPEND_WAIT: Duration = Duration::from_secs(30);

/// One line waiting to be appended: the append admission stamped for it,
/// the ports it is performed through, and the line as it was before its
/// stamp, for admission to stamp again under a rebind.
pub(crate) struct Queued {
    pub(crate) journal: Journal,
    issued: Issued,
    ports: Arc<InstalledPorts>,
    // The line as it was before its stamp, in its parts.
    folder: PathBuf,
    line: String,
    max_lines: u32,
    subject: Subject,
}

impl Queued {
    pub(crate) fn new(issued: Issued, ports: Arc<InstalledPorts>, unstamped: Unstamped) -> Self {
        let Unstamped {
            folder,
            journal,
            line,
            max_lines,
            subject,
        } = unstamped;
        Self {
            journal,
            issued,
            ports,
            folder,
            line,
            max_lines,
            subject,
        }
    }

    /// The line without its stamp; the stamp is dropped unused.
    pub(crate) fn into_unstamped(self) -> Unstamped {
        Unstamped {
            folder: self.folder,
            journal: self.journal,
            line: self.line,
            max_lines: self.max_lines,
            subject: self.subject,
        }
    }
}

struct ProjectQueue {
    folder: PathBuf,
    pending: VecDeque<Queued>,
    /// A task is appending this project's lines now.
    draining: bool,
    /// The gate's running count is raised for lines queued behind the
    /// running task, until their own task starts, so the quit waits for
    /// them ([`JournalQueue::hold_until_started`]).
    held: bool,
}

impl ProjectQueue {
    /// Lower the count [`Self::held`] raised, once: every take of the
    /// pending lines, every start and every removal of the queue goes
    /// through here.
    fn release_held(&mut self, gate: &Gate) {
        if std::mem::take(&mut self.held) {
            gate.leave();
        }
    }
}

/// How many drain tasks are running or about to, and the way to wait for none.
#[derive(Default)]
struct Gate {
    running: Mutex<usize>,
    idle: Condvar,
    /// Per project instance: lines put on the queue, and lines whose write
    /// has ended (done, failed or abandoned). What [`JournalMark`] and a
    /// close wait on.
    lines: Mutex<HashMap<ProjectId, Lines>>,
    written: Condvar,
}

struct Lines {
    folder: PathBuf,
    pushed: u64,
    written: u64,
    /// The last ticket given to a drain task of this project.
    tickets: u64,
    /// The tickets of its drain tasks still running: what a quit that
    /// takes the project's lines waits on, and nothing begun after.
    live: Vec<u64>,
}

impl Gate {
    /// One more running, which the quit waits for.
    fn enter(&self) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }

    /// One running fewer; the quit wakes to look again.
    fn leave(&self) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.idle.notify_all();
    }

    /// One more line of `project` in `folder` put on a queue, or waiting
    /// for its bind to be.
    fn count_pushed(&self, project: ProjectId, folder: &Path) {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(project)
            .or_insert_with(|| Lines {
                folder: folder.to_path_buf(),
                pushed: 0,
                written: 0,
                tickets: 0,
                live: Vec::new(),
            })
            .pushed += 1;
    }

    /// A drain task of `project` begins: its ticket, live until it ends.
    fn ticket(&self, project: ProjectId) -> Option<u64> {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let counted = lines.get_mut(&project)?;
        counted.tickets += 1;
        counted.live.push(counted.tickets);
        Some(counted.tickets)
    }

    /// The drain task holding `ticket` has ended; whoever waits on it wakes
    /// through [`Gate::count_written`].
    fn end_ticket(&self, project: ProjectId, ticket: u64) {
        if let Some(counted) = (self.lines.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&project)
        {
            counted.live.retain(|live| *live != ticket);
        }
    }

    /// Wait, at most `limit`, until every ticket of `tickets` of at least one
    /// of `projects` has ended. The projects whose tickets have all ended,
    /// empty when the time ran out first.
    fn wait_any_ended(
        &self,
        projects: &[ProjectId],
        tickets: &HashMap<ProjectId, Vec<u64>>,
        limit: Duration,
    ) -> Vec<ProjectId> {
        let ended = |lines: &HashMap<ProjectId, Lines>, project: &ProjectId| {
            let waited = tickets.get(project).map_or(&[][..], Vec::as_slice);
            lines
                .get(project)
                .is_none_or(|counted| !counted.live.iter().any(|live| waited.contains(live)))
        };
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let (lines, _wait) = self
            .written
            .wait_timeout_while(lines, limit, |lines| {
                !projects.iter().any(|project| ended(lines, project))
            })
            .unwrap_or_else(PoisonError::into_inner);
        (projects.iter())
            .filter(|project| ended(&lines, project))
            .copied()
            .collect()
    }

    fn count_written(&self, project: ProjectId, lines: usize) {
        if let Some(counted) = self
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&project)
        {
            counted.written += lines as u64;
        }
        self.written.notify_all();
    }

    /// Wait, at most `limit`, until each of `targets` has that many lines
    /// written. `false` when the time ran out first.
    fn wait_written(&self, targets: &[(ProjectId, u64)], limit: Duration) -> bool {
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let (_lines, wait) = self
            .written
            .wait_timeout_while(lines, limit, |lines| {
                targets.iter().any(|(project, target)| {
                    lines
                        .get(project)
                        .is_some_and(|lines| lines.written < *target)
                })
            })
            .unwrap_or_else(PoisonError::into_inner);
        !wait.timed_out()
    }
}

/// Counts a drain task for as long as it lives, and its lines as ended when
/// it is dropped, whether they were written, the write panicked or the task
/// was never run.
struct Running {
    gate: Arc<Gate>,
    project: ProjectId,
    lines: usize,
    /// A task carrying lines has one; a hold or a close's flush has none.
    ticket: Option<u64>,
}

impl Running {
    fn enter(gate: &Arc<Gate>, project: ProjectId, lines: usize) -> Self {
        gate.enter();
        Self {
            gate: Arc::clone(gate),
            project,
            lines,
            ticket: (lines > 0).then(|| gate.ticket(project)).flatten(),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket {
            self.gate.end_ticket(self.project, ticket);
        }
        self.gate.count_written(self.project, self.lines);
        self.gate.leave();
    }
}

/// Every line queued, up to the moment it was taken, for the projects in
/// one folder. A commit worker waits on it so that the edits of an agent
/// that has just run are in the journal before it reads it (#2253, "Commit
/// message summary"). Other folders' lines are neither waited for nor
/// counted.
pub(crate) struct JournalMark {
    gate: Option<Arc<Gate>>,
    targets: Vec<(ProjectId, u64)>,
}

impl JournalMark {
    /// A mark with nothing to wait for.
    #[cfg(test)]
    pub(crate) fn settled() -> Self {
        Self {
            gate: None,
            targets: Vec::new(),
        }
    }

    /// Wait, at most `limit`, until every line of the folder queued by then
    /// has been written. `false` when the time ran out first.
    pub(crate) fn wait(&self, limit: Duration) -> bool {
        self.gate
            .as_ref()
            .is_none_or(|gate| gate.wait_written(&self.targets, limit))
    }
}

/// The lines waiting to be written, by the project instance they belong to.
#[derive(Default)]
pub(crate) struct JournalQueue {
    projects: HashMap<ProjectId, ProjectQueue>,
    gate: Arc<Gate>,
    /// The project instances (with their folder; no instance for a line of
    /// none) whose last write failed and was said (the admission queue's;
    /// the other queue says every failure).
    failing: HashSet<(Option<ProjectId>, PathBuf)>,
}

/// Which queue a drain belongs to: the edit and access lines, or the
/// admission lines, which wait on a queue of their own (ADR-0008 D7). A
/// queue holds one lane's lines, so its batch says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Records,
    Admission,
}

impl Lane {
    /// The lane of the queue `batch` was taken from.
    fn of(batch: &[Queued]) -> Self {
        batch
            .first()
            .map_or(Self::Records, |item| Self::of_journal(item.journal))
    }

    /// The lane a line of `journal` waits on.
    pub(crate) fn of_journal(journal: Journal) -> Self {
        match journal {
            Journal::Admission => Self::Admission,
            Journal::Edits | Journal::Access => Self::Records,
        }
    }
}

/// Held while a project's lines wait for its bind
/// ([`JournalQueue::hold_for_bind`]); released when they are stamped and
/// started, or refused.
pub(crate) struct BindHold {
    running: Running,
}

impl BindHold {
    /// A line of the held project in `folder` waits for its bind: counted
    /// as queued, so a [`JournalMark`] taken now waits for it too.
    pub(crate) fn count_line(&self, folder: &Path) {
        self.running.gate.count_pushed(self.running.project, folder);
    }

    /// A waiting line was refused: it ends here, never written.
    pub(crate) fn line_refused(&self) {
        self.running.gate.count_written(self.running.project, 1);
    }
}

/// What the quit path writes: the lines that had not started, after the
/// writes in flight are done.
pub(crate) struct QuitFlush {
    gate: Arc<Gate>,
    lines: Vec<(ProjectId, PathBuf, Vec<Queued>)>,
    /// The drain tasks (both queues) each project whose lines were taken
    /// had running then: its taken lines wait for these, and only these.
    live: HashMap<ProjectId, Vec<u64>>,
}

impl QuitFlush {
    /// Is there nothing to wait for and nothing to write?
    pub(crate) fn is_idle(&self) -> bool {
        self.lines.is_empty()
            && *self
                .gate
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                == 0
    }

    /// Write each project's taken lines in order once its writes in flight
    /// at the take have ended (bounded; another project's are not waited
    /// for) and count them written (so a close of it waits for them, not
    /// for this flush), then wait for every write still running. What could
    /// not be written, each said once.
    pub(crate) fn run(self) -> Vec<String> {
        let deadline = std::time::Instant::now() + QUIT_WAIT;
        let mut timed_out = false;
        let mut written = Vec::new();
        let mut waiting = self.lines;
        while !waiting.is_empty() {
            let projects: Vec<ProjectId> = waiting.iter().map(|(project, ..)| *project).collect();
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let ended = self.gate.wait_any_ended(&projects, &self.live, left);
            timed_out |= ended.is_empty();
            let (ready, rest) = (waiting.into_iter())
                .partition::<Vec<_>, _>(|(project, ..)| timed_out || ended.contains(project));
            for (project, dir, batch) in ready {
                let taken = batch.len();
                written.extend(write_batch(&dir, batch));
                self.gate.count_written(project, taken);
            }
            waiting = rest;
        }
        let running = (self.gate.running.lock()).unwrap_or_else(PoisonError::into_inner);
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let (_running, wait) = (self.gate.idle)
            .wait_timeout_while(running, left, |running| *running > 0)
            .unwrap_or_else(PoisonError::into_inner);
        timed_out |= wait.timed_out();
        let mut failures = Vec::new();
        if timed_out {
            failures.push(format!(
                "{UNCONFIRMED}: a journal write was still running after {} s at quit",
                QUIT_WAIT.as_secs()
            ));
        }
        failures.extend(written);
        failures
    }

    /// This flush and `other`, a flush of a queue that shares this one's gate
    /// ([`JournalQueue::sharing_gate`]): one wait, then both queues' lines.
    pub(crate) fn and(mut self, other: Self) -> Self {
        debug_assert!(Arc::ptr_eq(&self.gate, &other.gate), "a gate of its own");
        self.lines.extend(other.lines);
        for (project, tickets) in other.live {
            let live = self.live.entry(project).or_default();
            live.extend(tickets);
            live.sort_unstable();
            live.dedup();
        }
        self
    }
}

/// What one project's close writes before its folder is released: the
/// project's lines that had not started, after its own writes in flight
/// are done. Another project's writes are neither waited for nor counted.
pub(crate) struct CloseFlush {
    gate: Arc<Gate>,
    project: ProjectId,
    folder: PathBuf,
    /// The lines written once those in flight are: every line queued
    /// before the close but the ones taken here.
    in_flight: u64,
    lines: Vec<Queued>,
    /// Keeps the quit waiting until this flush has run.
    _running: Running,
}

impl CloseFlush {
    /// The folder of the project closing.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Wait (bounded by [`CLOSE_WAIT`]) for the project's writes in flight,
    /// then write its lines that had not started, in order, under the
    /// stamps they were queued with. What could not be written, each said
    /// once; a wait that ran out is said too.
    pub(crate) fn run(self) -> Vec<String> {
        self.run_within(CLOSE_WAIT)
    }

    /// [`Self::run`], waiting at most `limit` for the writes in flight.
    pub(crate) fn run_within(self, limit: Duration) -> Vec<String> {
        let mut failures = Vec::new();
        if !self
            .gate
            .wait_written(&[(self.project, self.in_flight)], limit)
        {
            failures.push(format!(
                "{UNCONFIRMED} for the project in {}: a journal write was still running after \
                 {} s at its close",
                self.folder.display(),
                limit.as_secs()
            ));
        }
        let taken = self.lines.len();
        failures.extend(write_batch(&self.folder, self.lines));
        self.gate.count_written(self.project, taken);
        failures
    }
}

impl JournalQueue {
    /// An empty queue whose writes count on this queue's gate: the quit path
    /// waits for both, and a [`JournalMark`] counts both queues' lines.
    pub(crate) fn sharing_gate(&self) -> Self {
        Self {
            projects: HashMap::new(),
            gate: Arc::clone(&self.gate),
            failing: HashSet::new(),
        }
    }

    /// A write of `owner`'s lines in `project_dir` ended, `failed` or not:
    /// whether its failure is said. The first failure is; the next are not
    /// until a write of that project instance's lines succeeds again, so
    /// the admission journal, written at every request, does not flood
    /// Messages when it cannot be written. Two projects in one folder each
    /// have their own run of failures.
    pub(crate) fn newly_failing(
        &mut self,
        owner: Option<ProjectId>,
        project_dir: &Path,
        failed: bool,
    ) -> bool {
        let key = (owner, project_dir.to_path_buf());
        if !failed {
            self.failing.remove(&key);
            return false;
        }
        self.failing.insert(key)
    }

    /// Queue `item` for `project`, whose folder is `folder`. The task to
    /// start when none is running for it already; its lines are then
    /// appended in order.
    pub(crate) fn push(
        &mut self,
        project: ProjectId,
        folder: &Path,
        item: Queued,
    ) -> Task<Message> {
        self.hold(project, folder, item);
        match self.projects.get_mut(&project) {
            Some(queue) => Self::start_if_idle(&self.gate, project, queue),
            None => Task::none(),
        }
    }

    /// Queue `item` for `project` without starting its task, for a line
    /// made where no task can be returned: [`Self::start_idle`] starts it.
    pub(crate) fn hold(&mut self, project: ProjectId, folder: &Path, item: Queued) {
        self.hold_counted(project, folder, item);
        self.gate.count_pushed(project, folder);
    }

    /// [`Self::hold`] for a line already counted while it waited for its
    /// bind ([`BindHold::count_line`]).
    pub(crate) fn hold_counted(&mut self, project: ProjectId, folder: &Path, item: Queued) {
        let queue = self
            .projects
            .entry(project)
            .or_insert_with(|| ProjectQueue {
                folder: folder.to_path_buf(),
                pending: VecDeque::new(),
                draining: false,
                held: false,
            });
        queue.pending.push_back(item);
    }

    /// The tasks for every project whose lines wait with none running.
    pub(crate) fn start_idle(&mut self) -> Task<Message> {
        let Self { projects, gate, .. } = self;
        let tasks: Vec<_> = (projects.iter_mut())
            .map(|(project, queue)| Self::start_if_idle(gate, *project, queue))
            .collect();
        Task::batch(tasks)
    }

    /// `project`'s folder moved to `to` (a rename keeps its id): its lines
    /// counted, queued and failing are of `to` from now on, so a mark
    /// taken for `to` waits for them and a close names `to`.
    pub(crate) fn moved(&mut self, project: ProjectId, to: &Path) {
        if let Some(lines) = (self.gate.lines.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&project)
        {
            lines.folder = to.to_path_buf();
        }
        if let Some(queue) = self.projects.get_mut(&project) {
            queue.folder = to.to_path_buf();
        }
        let was_failing = self
            .failing
            .iter()
            .any(|(owner, _)| *owner == Some(project));
        if was_failing {
            self.failing.retain(|(owner, _)| *owner != Some(project));
            self.failing.insert((Some(project), to.to_path_buf()));
        }
    }

    /// The lines of the projects in `folder` queued so far, to be waited
    /// for by a worker that reads its journal.
    pub(crate) fn mark(&self, folder: &Path) -> JournalMark {
        let targets = self
            .gate
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, lines)| lines.folder == folder)
            .map(|(project, lines)| (*project, lines.pushed))
            .collect();
        JournalMark {
            gate: Some(Arc::clone(&self.gate)),
            targets,
        }
    }

    /// The lines of `project` a task has taken, to be waited for: every
    /// line counted less the `waiting` ones no task will take (as
    /// [`Self::close_flush`] counts its writes in flight).
    pub(crate) fn in_flight_mark(&self, project: ProjectId, waiting: usize) -> JournalMark {
        let targets = (self.gate.lines.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .get(&project)
            .map(|lines| (project, lines.pushed.saturating_sub(waiting as u64)))
            .into_iter()
            .collect();
        JournalMark {
            gate: Some(Arc::clone(&self.gate)),
            targets,
        }
    }

    /// A task for `project` ended: the task for what has waited since, if
    /// any; the project's queue is dropped when it is empty.
    pub(crate) fn drained(&mut self, project: ProjectId) -> Task<Message> {
        let Some(queue) = self.projects.get_mut(&project) else {
            return Task::none();
        };
        queue.draining = false;
        if queue.pending.is_empty() {
            queue.release_held(&self.gate);
            self.projects.remove(&project);
            return Task::none();
        }
        Self::start_if_idle(&self.gate, project, queue)
    }

    /// `project`'s lines that have not started, taken so no task starts
    /// them; its queue stays, so a task running for it still ends first.
    pub(crate) fn take_pending(&mut self, project: ProjectId) -> Vec<Queued> {
        let gate = &self.gate;
        self.projects
            .get_mut(&project)
            .map(|queue| {
                queue.release_held(gate);
                queue.pending.drain(..).collect()
            })
            .unwrap_or_default()
    }

    /// `project`'s lines just queued behind a task still running: the quit
    /// waits for them as for a write in flight until their own task starts,
    /// so a hold released now leaves no moment where nothing is counted.
    pub(crate) fn hold_until_started(&mut self, project: ProjectId) {
        let gate = &self.gate;
        if let Some(queue) = self.projects.get_mut(&project)
            && queue.draining
            && !queue.pending.is_empty()
            && !queue.held
        {
            gate.enter();
            queue.held = true;
        }
    }

    /// `project` closes: take its lines that have not started, so no task
    /// starts for them; [`Self::close_flush`] writes them.
    pub(crate) fn take_project(&mut self, project: ProjectId) -> Vec<Queued> {
        self.projects
            .remove(&project)
            .map(|mut queue| {
                queue.release_held(&self.gate);
                queue.pending.into_iter().collect()
            })
            .unwrap_or_default()
    }

    /// What `project`'s close writes: `lines`, the lines taken from every
    /// queue that shares this gate, after the project's writes in flight.
    /// `None` when the project has nothing taken and nothing in flight.
    pub(crate) fn close_flush(&self, project: ProjectId, lines: Vec<Queued>) -> Option<CloseFlush> {
        let (folder, pushed, written) = self
            .gate
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&project)
            .map(|lines| (lines.folder.clone(), lines.pushed, lines.written))?;
        let in_flight = pushed - lines.len() as u64;
        if lines.is_empty() && written >= in_flight {
            return None;
        }
        Some(CloseFlush {
            gate: Arc::clone(&self.gate),
            project,
            folder,
            in_flight,
            lines,
            _running: Running::enter(&self.gate, project, 0),
        })
    }

    /// A hold on the gate while `project`'s lines wait for its bind: the
    /// quit path waits for it as for a write in flight, so those lines are
    /// stamped and written, or said, before the app goes.
    pub(crate) fn hold_for_bind(&self, project: ProjectId) -> BindHold {
        BindHold {
            running: Running::enter(&self.gate, project, 0),
        }
    }

    /// The quit path: take every line that has not started (so no task starts
    /// for them), to be written after the writes in flight.
    pub(crate) fn take_for_quit(&mut self) -> QuitFlush {
        let lines: Vec<(ProjectId, PathBuf, Vec<Queued>)> = self
            .projects
            .iter_mut()
            .filter(|(_, queue)| !queue.pending.is_empty())
            .map(|(&project, queue)| {
                queue.release_held(&self.gate);
                let batch = queue.pending.drain(..).collect();
                (project, queue.folder.clone(), batch)
            })
            .collect();
        let counted = (self.gate.lines.lock()).unwrap_or_else(PoisonError::into_inner);
        let live = (lines.iter())
            .filter_map(|(project, ..)| Some((*project, counted.get(project)?.live.clone())))
            .collect();
        drop(counted);
        QuitFlush {
            gate: Arc::clone(&self.gate),
            lines,
            live,
        }
    }

    /// How many lines wait to be written, for tests.
    #[cfg(test)]
    pub(crate) fn outstanding(&self) -> usize {
        self.projects
            .values()
            .map(|queue| queue.pending.len())
            .sum()
    }

    fn start_if_idle(
        gate: &Arc<Gate>,
        project: ProjectId,
        queue: &mut ProjectQueue,
    ) -> Task<Message> {
        if queue.draining || queue.pending.is_empty() {
            return Task::none();
        }
        queue.draining = true;
        let batch: Vec<Queued> = queue.pending.drain(..).collect();
        let running = Running::enter(gate, project, batch.len());
        queue.release_held(gate);
        drain_task(project, queue.folder.clone(), batch, running)
    }
}

/// Append `batch` to the project's journals, in order, on a worker.
fn drain_task(
    project: ProjectId,
    folder: PathBuf,
    batch: Vec<Queued>,
    running: Running,
) -> Task<Message> {
    let reported = folder.clone();
    let lane = Lane::of(&batch);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let failures = write_batch(&folder, batch);
                drop(running);
                failures
            })
            .await
            .unwrap_or_else(|error| {
                vec![format!(
                    "{UNCONFIRMED}: the journal write did not finish: {error}"
                )]
            })
        },
        move |failures| {
            Message::Agent(AgentMsg::JournalDrained {
                project: reported.clone(),
                queue: Some(project),
                owner: Some(project),
                lane,
                failures,
            })
        },
    )
}

/// Perform every line's append; what is to be said of each, once. A
/// failure does not stop the lines after it.
pub(crate) fn write_batch(folder: &Path, batch: Vec<Queued>) -> Vec<String> {
    batch
        .into_iter()
        .filter_map(|item| {
            let journal = item.journal;
            said_of(folder, journal, append_now(item))
        })
        .collect()
}

/// The sink's answer to one append, or why none came in time.
pub(crate) type Answer = Result<Result<EffectResult, Lost>, mpsc::RecvTimeoutError>;

/// What is said of one append's answer, if anything. No answer, a lost
/// one or one of another kind says nothing of the line: not confirmed.
pub(crate) fn said_of(folder: &Path, journal: Journal, answer: Answer) -> Option<String> {
    let why = match answer {
        Ok(Ok(EffectResult::JournalAppended(outcome))) => {
            return said_of_outcome(folder, journal, outcome);
        }
        Ok(Ok(_)) => "the journal sink answered something else".to_string(),
        Ok(Err(Lost)) | Err(mpsc::RecvTimeoutError::Disconnected) => {
            "the journal sink lost the write".to_string()
        }
        Err(mpsc::RecvTimeoutError::Timeout) => format!(
            "the journal sink did not answer in {} s",
            APPEND_WAIT.as_secs()
        ),
    };
    Some(unconfirmed(folder, journal, &why))
}

/// Perform one stamped append and wait, bounded, for the sink's answer.
fn append_now(item: Queued) -> Answer {
    let Queued { issued, ports, .. } = item;
    let (answer, answered) = mpsc::channel();
    perform(
        &ports,
        issued,
        Reply::new(move |done: Result<EffectResult, Lost>| {
            // The receiver is gone only once this write stopped waiting.
            answer.send(done).ok();
        }),
    );
    answered.recv_timeout(APPEND_WAIT)
}
