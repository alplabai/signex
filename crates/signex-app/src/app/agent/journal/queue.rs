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

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, mpsc};
use std::time::Duration;

use iced::Task;
use signex_commands::admission::Subject;
use signex_io::{AppendCutoff, Lost, Reply};

use super::append::Journal;
use super::enqueue::Unstamped;
pub(crate) use super::flush::{CloseFlush, QuitFlush};
use super::gate::{Gate, Offered, Running};
use super::said::{UNCONFIRMED, not_written, said_of_outcome, unconfirmed};
use crate::app::Message;
use crate::app::ProjectId;
use crate::app::agent::AgentMsg;
use crate::app::core::ports::effect::{EffectResult, InstalledPorts, Issued, perform};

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
    /// Its id on the gate once counted ([`Gate::count_pushed`]), 0 before.
    pub(super) id: u64,
}

impl Queued {
    pub(crate) fn new(issued: Issued, ports: Arc<InstalledPorts>, unstamped: Unstamped) -> Self {
        let Unstamped {
            folder,
            journal,
            line,
            max_lines,
            subject,
            id,
        } = unstamped;
        Self {
            journal,
            issued,
            ports,
            folder,
            line,
            max_lines,
            subject,
            id,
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
            id: self.id,
        }
    }
}

/// The ids of `batch`'s lines.
pub(super) fn ids_of(batch: &[Queued]) -> Vec<u64> {
    batch.iter().map(|item| item.id).collect()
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

/// Every line queued, up to the moment it was taken, for the projects in
/// one folder. A commit worker waits on it so that the edits of an agent
/// that has just run are in the journal before it reads it (#2253, "Commit
/// message summary"). Other folders' lines are neither waited for nor
/// counted.
pub(crate) struct JournalMark {
    gate: Option<Arc<Gate>>,
    /// The lines, by id, not ended when the mark was taken (#4230).
    targets: Vec<(ProjectId, Vec<u64>)>,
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
            .is_none_or(|gate| gate.wait_lines_ended(&self.targets, limit))
    }
}

/// The lines waiting to be written, by the project instance they belong to.
#[derive(Default)]
pub(crate) struct JournalQueue {
    projects: HashMap<ProjectId, ProjectQueue>,
    gate: Arc<Gate>,
    /// The project instances (with their folder; no instance for a line of
    /// none) whose last write failed and was said (the admission queue's;
    /// the other queue says every failure), with what was said in that run.
    failing: HashMap<(Option<ProjectId>, PathBuf), Vec<String>>,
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
    /// A line of the held project in `folder`, of `journal`, waits for its
    /// bind: counted as queued, so a [`JournalMark`] taken now waits for it
    /// too, and said by a quit that ends while it still waits.
    pub(crate) fn count_line(&self, folder: &Path, journal: Journal) -> u64 {
        let (gate, project) = (&self.running.gate, self.running.project);
        let id = gate.count_pushed(project, folder);
        gate.bind_waits.wait(project, id, journal);
        id
    }

    /// The line `id`, counted earlier, of `journal`, waits for the bind
    /// again.
    pub(crate) fn wait_again(&self, id: u64, journal: Journal) {
        (self.running.gate.bind_waits).wait(self.running.project, id, journal);
    }

    /// The waiting line `id` is taken to be stamped or refused: whether it
    /// is still the taker's (`false`: a quit that ended said it as not
    /// written, and it is dropped unsaid).
    pub(crate) fn take_line(&self, id: u64) -> bool {
        (self.running.gate.bind_waits).take(self.running.project, id)
    }

    /// The waiting line `id` was refused: it ends here, never written.
    pub(crate) fn line_refused(&self, id: u64) {
        self.running.gate.lines_ended(self.running.project, &[id]);
    }
}

impl JournalQueue {
    /// An empty queue whose writes count on this queue's gate: the quit path
    /// waits for both, and a [`JournalMark`] counts both queues' lines.
    pub(crate) fn sharing_gate(&self) -> Self {
        Self {
            projects: HashMap::new(),
            gate: Arc::clone(&self.gate),
            failing: HashMap::new(),
        }
    }

    /// A write of `owner`'s lines in `project_dir` ended with `failures`
    /// (none when it succeeded): whether they are said. The first failure
    /// is; the next are not until a write of that project instance's lines
    /// succeeds again, so the admission journal, written at every request,
    /// does not flood Messages when it cannot be written. Two projects in
    /// one folder each have their own run of failures.
    pub(crate) fn newly_failing(
        &mut self,
        owner: Option<ProjectId>,
        project_dir: &Path,
        failures: &[String],
    ) -> bool {
        let key = (owner, project_dir.to_path_buf());
        if failures.is_empty() {
            self.failing.remove(&key);
            return false;
        }
        if self.failing.contains_key(&key) {
            return false;
        }
        self.failing.insert(key, failures.to_vec());
        true
    }

    /// What of `failures`, the admission lines of `owner` in `project_dir`
    /// a close could not write, is said: each failure not said yet in the
    /// project's run of failures, once (#4224). A failure already said is
    /// not said again; another one is.
    pub(crate) fn unsaid_at_close(
        &mut self,
        owner: Option<ProjectId>,
        project_dir: &Path,
        failures: Vec<String>,
    ) -> Vec<String> {
        if failures.is_empty() {
            return failures;
        }
        let said = (self.failing)
            .entry((owner, project_dir.to_path_buf()))
            .or_default();
        let mut unsaid = Vec::new();
        for failure in failures {
            if !said.contains(&failure) {
                said.push(failure.clone());
                unsaid.push(failure);
            }
        }
        unsaid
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
    pub(crate) fn hold(&mut self, project: ProjectId, folder: &Path, mut item: Queued) {
        item.id = self.gate.count_pushed(project, folder);
        self.hold_counted(project, folder, item);
    }

    /// [`Self::hold`] for a line already counted while it waited for its
    /// bind ([`BindHold::count_line`]). Once the quit took the lines, it
    /// goes to the quit's flush, behind them, or, once that has ended, is
    /// said as not written (#4229).
    pub(crate) fn hold_counted(&mut self, project: ProjectId, folder: &Path, item: Queued) {
        let item = match self.gate.offer(project, folder, item) {
            Offered::Open(item) => *item,
            Offered::Collected => return,
            Offered::Closed(journal, id) => {
                self.gate.lines_ended(project, &[id]);
                let said =
                    not_written(folder, journal, "it was queued after the quit's last write");
                crate::diagnostics::log_warning(format!("Agent journal: {said}"));
                return;
            }
        };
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
        let runs: Vec<Vec<String>> = (self.failing)
            .extract_if(|(owner, _), _| *owner == Some(project))
            .map(|(_, said)| said)
            .collect();
        if !runs.is_empty() {
            let said = runs.into_iter().flatten().collect();
            self.failing.insert((Some(project), to.to_path_buf()), said);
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
            .map(|(project, lines)| (*project, lines.open.iter().copied().collect()))
            .collect();
        JournalMark {
            gate: Some(Arc::clone(&self.gate)),
            targets,
        }
    }

    /// The lines of `project` a task has taken, to be waited for: every
    /// line not ended less the `waiting` ones no task will take.
    pub(crate) fn in_flight_mark(&self, project: ProjectId, waiting: &[u64]) -> JournalMark {
        let mut open = self.gate.open_lines(project);
        open.retain(|id| !waiting.contains(id));
        let targets = vec![(project, open)];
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
    /// queue that shares this gate, and the project's lines a quit already
    /// under way took or collected and has not started, in the order they
    /// were queued, after the project's writes in flight; so its folder is
    /// released only once they are written or said. `None` when the
    /// project has nothing taken and nothing in flight.
    pub(crate) fn close_flush(
        &self,
        project: ProjectId,
        mut lines: Vec<Queued>,
    ) -> Option<CloseFlush> {
        let folder = (self.gate.lines.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .get(&project)
            .map(|lines| lines.folder.clone())?;
        // Counted before it takes from the quit, so the quit never sees
        // the lines gone with nothing running.
        let running = Running::enter(&self.gate, project, Vec::new());
        let collected = self.gate.take_collected(project);
        #[cfg(test)]
        self.gate.report_took(false, &collected);
        lines.extend(collected.into_iter().map(|line| line.item));
        lines.sort_by_key(|line| line.id);
        // Its lines not ended less those it takes.
        let taken = ids_of(&lines);
        let mut in_flight = self.gate.open_lines(project);
        in_flight.retain(|id| !taken.contains(id));
        if lines.is_empty() && in_flight.is_empty() {
            return None;
        }
        Some(CloseFlush {
            gate: Arc::clone(&self.gate),
            project,
            folder,
            in_flight,
            lines,
            _running: running,
        })
    }

    /// A close's answer of `lane` for its kept lines `ticket` is handled:
    /// whether it says them (`false`: the quit already did).
    pub(crate) fn claim_kept(&self, ticket: u64, lane: Lane) -> bool {
        self.gate.kept.claim(ticket, lane)
    }

    /// When `project`'s appends stop: set by its close or the quit.
    pub(crate) fn cutoff(&self, project: ProjectId) -> AppendCutoff {
        self.gate.cutoff(project)
    }

    /// A hold on the gate while `project`'s lines wait for its bind: the
    /// quit path waits for it as for a write in flight, so those lines are
    /// stamped and written, or said, before the app goes.
    pub(crate) fn hold_for_bind(&self, project: ProjectId) -> BindHold {
        BindHold {
            running: Running::hold(&self.gate, project),
        }
    }

    /// The quit path: take every line that has not started (so no task starts
    /// for them) into the quit's collecting, each behind its project's
    /// earlier lines, as a line queued later goes; a close takes its
    /// project's from there, so every line not started has one owner.
    pub(crate) fn take_for_quit(&mut self) -> QuitFlush {
        self.gate.collect_for_quit();
        let gate = &self.gate;
        let taken: Vec<(ProjectId, PathBuf, Queued)> = (self.projects.iter_mut())
            .flat_map(|(&project, queue)| {
                queue.release_held(gate);
                let folder = queue.folder.clone();
                (queue.pending.drain(..)).map(move |item| (project, folder.clone(), item))
            })
            .collect();
        for (project, folder, item) in taken {
            self.hold_counted(project, &folder, item);
        }
        QuitFlush {
            gate: Arc::clone(&self.gate),
        }
    }

    /// Whether the app quits: its quit path took the lines.
    pub(crate) fn quit_started(&self) -> bool {
        self.gate.quit_started()
    }

    /// Nothing waits to be written and no write runs, for tests: what a
    /// quit taking the lines now would find, without taking them.
    #[cfg(test)]
    pub(crate) fn is_settled(&self) -> bool {
        self.projects.values().all(|queue| queue.pending.is_empty()) && self.gate.is_idle()
    }

    /// The ids of `project`'s lines not ended, for tests.
    #[cfg(test)]
    pub(crate) fn open_line_ids(&self, project: ProjectId) -> Vec<u64> {
        self.gate.open_lines(project)
    }

    /// Run `hook` with each line's id before it is offered, and send
    /// `taken` each batch the quit's loop or a close takes, for tests.
    #[cfg(test)]
    pub(crate) fn watch_offers(
        &self,
        hook: super::gate::OfferHook,
        taken: mpsc::Sender<super::gate::Took>,
    ) {
        *self
            .gate
            .before_offer
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(hook);
        *self
            .gate
            .taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(taken);
    }

    /// The most of the quit's jobs for `project` alive at once, for tests.
    #[cfg(test)]
    pub(crate) fn most_quit_jobs(&self, project: ProjectId) -> usize {
        self.gate.most_quit_jobs(project)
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
        let running = Running::enter(gate, project, ids_of(&batch));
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
                // Handed over before the task counts as ended, so a quit
                // waiting for it says them (#4223).
                let failures = running.gate.hand_over(write_batch(&folder, batch));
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
                kept: None,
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
    append_within(item, APPEND_WAIT)
}

/// [`append_now`], waiting at most `wait` for the answer.
pub(super) fn append_within(item: Queued, wait: Duration) -> Answer {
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
    answered.recv_timeout(wait)
}
