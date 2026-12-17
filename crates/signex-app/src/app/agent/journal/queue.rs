//! The ordered per-project queue of journal lines (#2253). `update` only puts
//! a line on it; one task per project at a time appends what is waiting, off
//! the update thread, in the order the events happened. What the task reports
//! comes back as `AgentMsg::JournalDrained`; the admission queue's failure
//! reaches Messages once until it writes again (`newly_failing`). The quit
//! path takes what has not started and waits for what has (`take_for_quit`).
//! See `docs/AGENT_JOURNALS.md`, "Writing".

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use iced::Task;

use super::append::{Journal, append_line};
use crate::app::Message;
use crate::app::agent::AgentMsg;

/// How long the quit path waits for a write in flight.
pub(crate) const QUIT_WAIT: Duration = Duration::from_secs(10);

/// One line waiting to be appended.
#[derive(Debug, Clone)]
pub(crate) struct Queued {
    pub(crate) journal: Journal,
    pub(crate) line: String,
    pub(crate) max_lines: u32,
}

#[derive(Default)]
struct ProjectQueue {
    pending: VecDeque<Queued>,
    /// A task is appending this project's lines now.
    draining: bool,
}

/// How many drain tasks are running or about to, and the way to wait for none.
#[derive(Default)]
struct Gate {
    running: Mutex<usize>,
    idle: Condvar,
    /// Per project folder: lines put on the queue, and lines whose write has
    /// ended (done, failed or abandoned). What [`JournalMark`] waits on.
    lines: Mutex<BTreeMap<PathBuf, Lines>>,
    written: Condvar,
}

#[derive(Default)]
struct Lines {
    pushed: u64,
    written: u64,
}

/// Counts a drain task for as long as it lives, and its lines as ended when
/// it is dropped, whether they were written, the write panicked or the task
/// was never run.
struct Running {
    gate: Arc<Gate>,
    project: PathBuf,
    lines: usize,
}

impl Running {
    fn enter(gate: &Arc<Gate>, project: &Path, lines: usize) -> Self {
        *gate.running.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Self {
            gate: Arc::clone(gate),
            project: project.to_path_buf(),
            lines,
        }
    }
}

/// Every line of one project queued up to the moment it was taken. A commit
/// worker waits on it so that the edits of an agent that has just run are in
/// the journal before it reads it (#2253, "Commit message summary"). Other
/// projects' lines are neither waited for nor counted.
pub(crate) struct JournalMark {
    gate: Option<Arc<Gate>>,
    project: PathBuf,
    target: u64,
}

impl JournalMark {
    /// A mark with nothing to wait for.
    #[cfg(test)]
    pub(crate) fn settled() -> Self {
        Self {
            gate: None,
            project: PathBuf::new(),
            target: 0,
        }
    }

    /// Wait, at most `limit`, until every line of the project queued by then
    /// has been written. `false` when the time ran out first.
    pub(crate) fn wait(&self, limit: Duration) -> bool {
        let Some(gate) = &self.gate else {
            return true;
        };
        let lines = gate.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let (_lines, wait) = gate
            .written
            .wait_timeout_while(lines, limit, |lines| {
                lines
                    .get(&self.project)
                    .is_some_and(|lines| lines.written < self.target)
            })
            .unwrap_or_else(PoisonError::into_inner);
        !wait.timed_out()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.gate
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(self.project.clone())
            .or_default()
            .written += self.lines as u64;
        self.gate.written.notify_all();
        let mut running = self
            .gate
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *running -= 1;
        self.gate.idle.notify_all();
    }
}

/// The lines waiting to be written, by the project folder they belong to.
#[derive(Default)]
pub(crate) struct JournalQueue {
    projects: BTreeMap<PathBuf, ProjectQueue>,
    gate: Arc<Gate>,
    /// The project folders whose last write failed and was said (the
    /// admission queue's; the other queue says every failure).
    failing: BTreeSet<PathBuf>,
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
        match batch.first().map(|item| item.journal) {
            Some(Journal::Admission) => Self::Admission,
            _ => Self::Records,
        }
    }
}

/// What the quit path writes: the lines that had not started, after the
/// writes in flight are done.
pub(crate) struct QuitFlush {
    gate: Arc<Gate>,
    lines: Vec<(PathBuf, Vec<Queued>)>,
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

    /// Wait (bounded) for the writes in flight, then write the rest in order.
    /// What could not be written, each said once.
    pub(crate) fn run(self) -> Vec<String> {
        let mut failures = Vec::new();
        let running = self
            .gate
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (running, wait) = self
            .gate
            .idle
            .wait_timeout_while(running, QUIT_WAIT, |running| *running > 0)
            .unwrap_or_else(PoisonError::into_inner);
        if wait.timed_out() {
            failures.push(format!(
                "a journal write was still running after {} s at quit; its lines may be missing",
                QUIT_WAIT.as_secs()
            ));
        }
        drop(running);
        for (dir, batch) in &self.lines {
            failures.extend(write_batch(dir, batch));
        }
        failures
    }

    /// This flush and `other`, a flush of a queue that shares this one's gate
    /// ([`JournalQueue::sharing_gate`]): one wait, then both queues' lines.
    pub(crate) fn and(mut self, other: Self) -> Self {
        debug_assert!(Arc::ptr_eq(&self.gate, &other.gate), "a gate of its own");
        self.lines.extend(other.lines);
        self
    }
}

impl JournalQueue {
    /// An empty queue whose writes count on this queue's gate: the quit path
    /// waits for both, and a [`JournalMark`] counts both queues' lines.
    pub(crate) fn sharing_gate(&self) -> Self {
        Self {
            projects: BTreeMap::new(),
            gate: Arc::clone(&self.gate),
            failing: BTreeSet::new(),
        }
    }

    /// A write for `project_dir` ended, `failed` or not: whether its failure
    /// is said. The first failure is; the next are not until a write of the
    /// project's lines succeeds again, so the admission journal, written at
    /// every request, does not flood Messages when it cannot be written.
    pub(crate) fn newly_failing(&mut self, project_dir: &Path, failed: bool) -> bool {
        if !failed {
            self.failing.remove(project_dir);
            return false;
        }
        self.failing.insert(project_dir.to_path_buf())
    }

    /// Queue `item` for `project_dir`. The task to start when none is running
    /// for it already; its lines are then appended in order.
    pub(crate) fn push(&mut self, project_dir: &Path, item: Queued) -> Task<Message> {
        self.hold(project_dir, item);
        let queue = self.projects.entry(project_dir.to_path_buf()).or_default();
        Self::start_if_idle(&self.gate, project_dir, queue)
    }

    /// Queue `item` for `project_dir` without starting its task, for a line
    /// made where no task can be returned: [`Self::start_idle`] starts it.
    pub(crate) fn hold(&mut self, project_dir: &Path, item: Queued) {
        let queue = self.projects.entry(project_dir.to_path_buf()).or_default();
        queue.pending.push_back(item);
        self.gate
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(project_dir.to_path_buf())
            .or_default()
            .pushed += 1;
    }

    /// The tasks for every project whose lines wait with none running.
    pub(crate) fn start_idle(&mut self) -> Task<Message> {
        let Self { projects, gate, .. } = self;
        let tasks: Vec<_> = (projects.iter_mut())
            .map(|(dir, queue)| Self::start_if_idle(gate, dir, queue))
            .collect();
        Task::batch(tasks)
    }

    /// The lines of `project_dir` queued so far, to be waited for by a worker
    /// that reads its journal.
    pub(crate) fn mark(&self, project_dir: &Path) -> JournalMark {
        let pushed = self
            .gate
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(project_dir)
            .map_or(0, |lines| lines.pushed);
        JournalMark {
            gate: Some(Arc::clone(&self.gate)),
            project: project_dir.to_path_buf(),
            target: pushed,
        }
    }

    /// A task for `project_dir` ended: the task for what has waited since, if
    /// any; the project's queue is dropped when it is empty.
    pub(crate) fn drained(&mut self, project_dir: &Path) -> Task<Message> {
        let Some(queue) = self.projects.get_mut(project_dir) else {
            return Task::none();
        };
        queue.draining = false;
        if queue.pending.is_empty() {
            self.projects.remove(project_dir);
            return Task::none();
        }
        Self::start_if_idle(&self.gate, project_dir, queue)
    }

    /// The quit path: take every line that has not started (so no task starts
    /// for them), to be written after the writes in flight.
    pub(crate) fn take_for_quit(&mut self) -> QuitFlush {
        let lines = self
            .projects
            .iter_mut()
            .filter(|(_, queue)| !queue.pending.is_empty())
            .map(|(dir, queue)| (dir.clone(), queue.pending.drain(..).collect()))
            .collect();
        QuitFlush {
            gate: Arc::clone(&self.gate),
            lines,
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
        project_dir: &Path,
        queue: &mut ProjectQueue,
    ) -> Task<Message> {
        if queue.draining || queue.pending.is_empty() {
            return Task::none();
        }
        queue.draining = true;
        let batch: Vec<Queued> = queue.pending.drain(..).collect();
        let running = Running::enter(gate, project_dir, batch.len());
        drain_task(project_dir.to_path_buf(), batch, running)
    }
}

/// Append `batch` to the project's journals, in order, on a worker.
fn drain_task(project_dir: PathBuf, batch: Vec<Queued>, running: Running) -> Task<Message> {
    let reported = project_dir.clone();
    let lane = Lane::of(&batch);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let failures = write_batch(&project_dir, &batch);
                drop(running);
                failures
            })
            .await
            .unwrap_or_else(|error| vec![format!("the journal write did not finish: {error}")])
        },
        move |failures| {
            Message::Agent(AgentMsg::JournalDrained {
                project: reported.clone(),
                lane,
                failures,
            })
        },
    )
}

/// Append every line; what failed, said once each. A failure does not stop
/// the lines after it.
pub(crate) fn write_batch(project_dir: &Path, batch: &[Queued]) -> Vec<String> {
    batch
        .iter()
        .filter_map(|item| append_line(project_dir, item.journal, &item.line, item.max_lines).err())
        .collect()
}
