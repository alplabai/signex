//! The gate both journal queues count on (#2253, IO grant series S4): the
//! drain tasks running, the lines of each project instance queued and
//! ended, the lines collected for the quit, and the cutoff its appends
//! stop at (#4223). What the quit, a close and a commit's mark
//! wait on. See `docs/AGENT_JOURNALS.md`, "Writing".

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use signex_io::AppendCutoff;

use super::append::Journal;
use super::queue::Queued;
use crate::app::ProjectId;
use crate::io_ports::TimeLimit;

/// How many drain tasks are running or about to, and the way to wait for none.
#[derive(Default)]
pub(super) struct Gate {
    running: Mutex<Count>,
    pub(super) idle: Condvar,
    /// Per project instance: lines put on the queue, and lines whose write
    /// has ended (done, failed or abandoned). What a `JournalMark` and a
    /// close wait on.
    pub(super) lines: Mutex<HashMap<ProjectId, Lines>>,
    written: Condvar,
    cutoffs: Mutex<Cutoffs>,
    after_quit: Mutex<AfterQuit>,
    /// Paired with `after_quit`: a line was collected or a write ended.
    changed: Condvar,
    /// What closes said, until their answer or the quit says it.
    pub(super) kept: super::kept::Kept,
    /// The lines waiting for their bind, and the holds they keep.
    pub(super) bind_waits: super::bind_waits::BindWaits,
    /// The projects a quit job runs for, shared by every quit flush on
    /// this gate.
    quit_busy: Mutex<HashSet<ProjectId>>,
    /// Per project: the quit's jobs alive now, and the most alive at once.
    #[cfg(test)]
    quit_jobs: Mutex<HashMap<ProjectId, (usize, usize)>>,
    /// Run with each line's id before it is offered, for a test to fix an
    /// interleaving.
    #[cfg(test)]
    pub(super) before_offer: Mutex<Option<OfferHook>>,
    /// Told each batch the quit's loop or a close takes from the collecting.
    #[cfg(test)]
    pub(super) taken: Mutex<Option<std::sync::mpsc::Sender<Took>>>,
}

/// A test's hook on each line's id before it is offered.
#[cfg(test)]
pub(crate) type OfferHook = Box<dyn FnMut(u64) + Send>;

/// Lines taken from the collecting, for tests: by the quit's loop or a
/// close, their ids, and whether the gate was idle right after the take
/// (a quit seeing that may end its flush).
#[cfg(test)]
pub(crate) struct Took {
    pub(crate) by_quit: bool,
    pub(crate) ids: Vec<u64>,
    pub(crate) idle: bool,
}

/// What runs on the gate: every drain task, close flush and hold, and of
/// them the holds for a bind, changed together under one lock so the quit
/// never sees a write hidden behind a hold or a hold taken for a write.
#[derive(Default)]
struct Count {
    all: usize,
    holds: usize,
}

/// Where a line not started goes once the quit took the lines (#4229): the
/// lines it took and each queued after, into the quit's own flush, until
/// that flush has ended; then nowhere, and it is said as not written. A
/// close takes its project's lines from here, so each has one owner.
#[derive(Default)]
enum AfterQuit {
    /// No quit has taken the lines: a line starts its own write.
    #[default]
    Open,
    /// The quit took the lines and its flush has not ended: lines collect
    /// here, in the order queued, for it to write.
    Collecting(Vec<Collected>),
    /// The quit's flush has ended: no line is written any more.
    Closed,
}

/// A line collected for the quit. It waits for its project's lines with a
/// lower id: those were counted before it, and no line counted later gets
/// one. Once the quit's flush runs, a project's lines are offered in id
/// order, so when a job takes a line each lower one is already collected,
/// taken (by a drain task, a quit job or a close) or ended, never still to
/// come.
pub(super) struct Collected {
    pub(super) project: ProjectId,
    pub(super) folder: PathBuf,
    pub(super) item: Queued,
}

/// What [`Gate::next_collected`] found.
pub(super) enum NextCollected {
    /// One project's lines, in id order, and the job that holds them.
    Lines(QuitJob, Vec<Collected>),
    /// The collecting has ended.
    Closed,
    /// The time ran out with a write still running.
    TimedOut,
}

/// What became of a line offered to [`Gate::offer`].
pub(super) enum Offered {
    /// No quit: queue it as ever.
    Open(Box<Queued>),
    /// The quit's flush writes it.
    Collected,
    /// The quit's flush has ended: it is not written, of this journal; its
    /// id.
    Closed(Journal, u64),
}

pub(super) struct Lines {
    pub(super) folder: PathBuf,
    pub(super) pushed: u64,
    pub(super) written: u64,
    /// The id given to the last line counted.
    last_line: u64,
    /// The ids of its lines counted and not ended: what a mark waits on,
    /// line by line, so a line queued later cannot stand in for one of
    /// them (#4230).
    pub(super) open: BTreeSet<u64>,
}

/// The cutoff of each project instance's appends, and the one the quit set
/// for every instance, a later one included.
#[derive(Default)]
struct Cutoffs {
    by_project: HashMap<ProjectId, AppendCutoff>,
    all: Option<Instant>,
    /// What drain tasks that ended once the quit began handed to it to say.
    handed: Vec<String>,
}

impl Gate {
    /// One more running, which the quit waits for; `hold` when it is a hold
    /// for a bind, not a write.
    pub(super) fn enter_as(&self, hold: bool) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.all += 1;
        running.holds += usize::from(hold);
    }

    /// [`Self::enter_as`] for a write.
    pub(super) fn enter(&self) {
        self.enter_as(false);
    }

    /// [`Self::leave_as`] for a write.
    pub(super) fn leave(&self) {
        self.leave_as(false);
    }

    /// No write and no hold runs.
    pub(super) fn is_idle(&self) -> bool {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .all
            == 0
    }

    /// One running fewer (`hold` as it entered); the quit wakes to look
    /// again.
    pub(super) fn leave_as(&self, hold: bool) {
        {
            let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            running.all -= 1;
            running.holds -= usize::from(hold);
        }
        self.idle.notify_all();
        // Under the quit's own lock, so a quit that just found a write
        // running and is about to wait cannot miss this.
        let _after = (self.after_quit.lock()).unwrap_or_else(PoisonError::into_inner);
        self.changed.notify_all();
    }

    /// One more line of `project` in `folder` put on a queue, or waiting
    /// for its bind to be.
    /// The line's id, open until [`Self::lines_ended`].
    pub(super) fn count_pushed(&self, project: ProjectId, folder: &Path) -> u64 {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let counted = lines.entry(project).or_insert_with(|| Lines {
            folder: folder.to_path_buf(),
            pushed: 0,
            written: 0,
            last_line: 0,
            open: BTreeSet::new(),
        });
        counted.pushed += 1;
        counted.last_line += 1;
        counted.open.insert(counted.last_line);
        counted.last_line
    }

    /// The lines `ids` of `project` ended: written, failed or abandoned.
    pub(super) fn lines_ended(&self, project: ProjectId, ids: &[u64]) {
        if let Some(counted) = self
            .lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&project)
        {
            for id in ids {
                // A line ended twice (its job's guard ends it again) counts once.
                if counted.open.remove(id) {
                    counted.written += 1;
                }
            }
        }
        self.written.notify_all();
    }

    /// Wait, at most `limit`, until no line of `project` with an id below
    /// `id` is open: its turn. `false` when the time ran out first.
    pub(super) fn wait_turn(&self, project: ProjectId, id: u64, limit: Duration) -> bool {
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let (_lines, wait) = self
            .written
            .wait_timeout_while(lines, limit, |lines| {
                (lines.get(&project))
                    .is_some_and(|lines| lines.open.first().is_some_and(|open| *open < id))
            })
            .unwrap_or_else(PoisonError::into_inner);
        !wait.timed_out()
    }

    /// The ids of `project`'s lines not ended yet.
    pub(super) fn open_lines(&self, project: ProjectId) -> Vec<u64> {
        (self.lines.lock().unwrap_or_else(PoisonError::into_inner))
            .get(&project)
            .map(|lines| lines.open.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Wait, at most `limit`, until none of the lines in `targets` (by
    /// project) is open. `false` when the time ran out first.
    pub(super) fn wait_lines_ended(
        &self,
        targets: &[(ProjectId, Vec<u64>)],
        limit: Duration,
    ) -> bool {
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let (_lines, wait) = self
            .written
            .wait_timeout_while(lines, limit, |lines| {
                targets.iter().any(|(project, ids)| {
                    lines
                        .get(project)
                        .is_some_and(|lines| ids.iter().any(|id| lines.open.contains(id)))
                })
            })
            .unwrap_or_else(PoisonError::into_inner);
        !wait.timed_out()
    }

    /// The cutoff `project`'s appends stop at; one the quit set already
    /// holds for it too.
    pub(super) fn cutoff(&self, project: ProjectId) -> AppendCutoff {
        let mut cutoffs = self.cutoffs.lock().unwrap_or_else(PoisonError::into_inner);
        let all = cutoffs.all;
        (cutoffs.by_project.entry(project))
            .or_insert_with(|| {
                let cutoff = AppendCutoff::default();
                if let Some(at) = all {
                    cutoff.cut_at(at);
                }
                cutoff
            })
            .clone()
    }

    /// `project`'s appends stop at `at` (its close).
    pub(super) fn cut(&self, project: ProjectId, at: Instant) {
        self.cutoff(project).cut_at(at);
    }

    /// Every project instance's appends stop at `at` (the quit), one seen
    /// first later included.
    pub(super) fn cut_all(&self, at: Instant) {
        let mut cutoffs = self.cutoffs.lock().unwrap_or_else(PoisonError::into_inner);
        cutoffs.all = Some(cutoffs.all.map_or(at, |earlier| earlier.min(at)));
        for cutoff in cutoffs.by_project.values() {
            cutoff.cut_at(at);
        }
    }

    /// A drain task ended with `failures`: once the quit has begun they are
    /// handed to it, which says them before the app exits, and none is
    /// left for the task's own answer; before, they are the answer's.
    pub(super) fn hand_over(&self, failures: Vec<String>) -> Vec<String> {
        let mut cutoffs = self.cutoffs.lock().unwrap_or_else(PoisonError::into_inner);
        if cutoffs.all.is_none() {
            return failures;
        }
        cutoffs.handed.extend(failures);
        Vec::new()
    }

    /// The quit took the lines: from now on a line queued goes to its
    /// flush ([`Self::offer`]).
    pub(super) fn collect_for_quit(&self) {
        let mut after = self
            .after_quit
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if matches!(*after, AfterQuit::Open) {
            *after = AfterQuit::Collecting(Vec::new());
        }
    }

    /// Whether the quit took the lines.
    pub(super) fn quit_started(&self) -> bool {
        let after = self
            .after_quit
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        !matches!(*after, AfterQuit::Open)
    }

    /// A line of `project` in `folder`, already counted, is queued.
    pub(super) fn offer(&self, project: ProjectId, folder: &Path, item: Queued) -> Offered {
        #[cfg(test)]
        if let Some(hook) = (self
            .before_offer
            .lock()
            .unwrap_or_else(PoisonError::into_inner))
        .as_mut()
        {
            hook(item.id);
        }
        let mut after = self
            .after_quit
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match &mut *after {
            AfterQuit::Open => Offered::Open(Box::new(item)),
            AfterQuit::Collecting(lines) => {
                lines.push(Collected {
                    project,
                    folder: folder.to_path_buf(),
                    item,
                });
                self.changed.notify_all();
                Offered::Collected
            }
            AfterQuit::Closed => Offered::Closed(item.journal, item.id),
        }
    }

    /// Take `project`'s lines collected for the quit and not taken by it
    /// yet: its close writes them, before its folder is released.
    pub(super) fn take_collected(&self, project: ProjectId) -> Vec<Collected> {
        let mut after = (self.after_quit.lock()).unwrap_or_else(PoisonError::into_inner);
        let AfterQuit::Collecting(lines) = &mut *after else {
            return Vec::new();
        };
        let (mine, rest) = std::mem::take(lines)
            .into_iter()
            .partition(|line| line.project == project);
        *lines = rest;
        #[cfg(test)]
        self.report_took(false, &mine);
        mine
    }

    /// One of the quit's jobs for `project` starts (`true`) or ends.
    #[cfg(test)]
    pub(super) fn count_quit_job(&self, project: ProjectId, starts: bool) {
        let mut jobs = (self.quit_jobs.lock()).unwrap_or_else(PoisonError::into_inner);
        let (alive, most) = jobs.entry(project).or_default();
        if starts {
            *alive += 1;
            *most = (*most).max(*alive);
        } else {
            *alive -= 1;
        }
    }

    /// The most of the quit's jobs for `project` alive at once.
    #[cfg(test)]
    pub(super) fn most_quit_jobs(&self, project: ProjectId) -> usize {
        let jobs = (self.quit_jobs.lock()).unwrap_or_else(PoisonError::into_inner);
        jobs.get(&project).map_or(0, |(_, most)| *most)
    }

    /// Tell a watching test that `lines` were taken from the collecting.
    #[cfg(test)]
    pub(super) fn report_took(&self, by_quit: bool, lines: &[Collected]) {
        use crate::ignore::IgnoreResult as _;
        let taken = (self.taken.lock()).unwrap_or_else(PoisonError::into_inner);
        if let Some(taken) = taken.as_ref() {
            let ids = lines.iter().map(|line| line.item.id).collect();
            let idle = self.is_idle();
            (taken.send(Took { by_quit, ids, idle })).ignore("the test no longer listens");
        }
    }

    /// Whether lines wait in the quit's collecting, for tests.
    #[cfg(test)]
    pub(super) fn has_collected(&self) -> bool {
        let after = (self.after_quit.lock()).unwrap_or_else(PoisonError::into_inner);
        matches!(&*after, AfterQuit::Collecting(lines) if !lines.is_empty())
    }

    /// Wait, within `deadline`, for lines collected for the quit of a
    /// project with no quit job running, of this flush or another quit's on
    /// the same gate, and take that project's, in id order, with their job:
    /// the project busy and its lines running in the step that takes them.
    /// A busy project's lines stay, so a close can still take them. None
    /// collected and no write running: the collecting ends here, in one
    /// step, so no line can come in between.
    pub(super) fn next_collected(self: &Arc<Self>, deadline: &TimeLimit) -> NextCollected {
        let mut after = (self.after_quit.lock()).unwrap_or_else(PoisonError::into_inner);
        loop {
            let AfterQuit::Collecting(lines) = &mut *after else {
                return NextCollected::Closed;
            };
            let busy = (self.quit_busy.lock()).unwrap_or_else(PoisonError::into_inner);
            let free = (lines.iter().map(|line| line.project)).find(|p| !busy.contains(p));
            drop(busy);
            if let Some(project) = free {
                let (mut mine, rest): (Vec<_>, _) = std::mem::take(lines)
                    .into_iter()
                    .partition(|line| line.project == project);
                *lines = rest;
                mine.sort_by_key(|line| line.item.id);
                let job = QuitJob::enter(self, project, &mine);
                #[cfg(test)]
                self.report_took(true, &mine);
                return NextCollected::Lines(job, mine);
            }
            // A busy project's job counts as running, so lines left here
            // never meet an idle gate.
            if lines.is_empty() && self.is_idle() {
                *after = AfterQuit::Closed;
                return NextCollected::Closed;
            }
            let left = deadline.left();
            if left.is_zero() {
                return NextCollected::TimedOut;
            }
            after = (self.changed.wait_timeout(after, left))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// The quit's flush ends now: what was collected and not written yet.
    pub(super) fn close_after_quit(&self) -> Vec<Collected> {
        let mut after = self
            .after_quit
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *after, AfterQuit::Closed) {
            AfterQuit::Collecting(lines) => lines,
            AfterQuit::Open | AfterQuit::Closed => Vec::new(),
        }
    }

    /// The quit's end: each line still waiting for its bind, ended, with
    /// its folder and journal, for the quit to say as not written.
    pub(super) fn end_bind_waits(&self) -> Vec<(PathBuf, Journal)> {
        let mut ended = Vec::new();
        for (project, id, journal) in self.bind_waits.take_all() {
            let folder = (self.lines.lock().unwrap_or_else(PoisonError::into_inner))
                .get(&project)
                .map(|lines| lines.folder.clone());
            self.lines_ended(project, &[id]);
            ended.extend(folder.map(|folder| (folder, journal)));
        }
        ended
    }

    /// Whether a write is running, not only holds for a bind: both counts
    /// read under the one lock they change under.
    pub(super) fn writes_running(&self) -> bool {
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.all > running.holds
    }

    /// What the drain tasks handed to the quit, taken once.
    pub(super) fn take_handed(&self) -> Vec<String> {
        let mut cutoffs = self.cutoffs.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut cutoffs.handed)
    }
}

/// Counts a drain task, a close's flush or one of the quit's own writes for
/// as long as it lives, and its lines as ended when it is dropped, whether
/// they were written, the write panicked or the task was never run.
pub(super) struct Running {
    pub(super) gate: Arc<Gate>,
    pub(super) project: ProjectId,
    /// The ids of the lines it carries.
    lines: Vec<u64>,
    /// A hold for a bind, which runs no write.
    hold: bool,
}

impl Running {
    pub(super) fn enter(gate: &Arc<Gate>, project: ProjectId, lines: Vec<u64>) -> Self {
        gate.enter();
        Self {
            gate: Arc::clone(gate),
            project,
            lines,
            hold: false,
        }
    }

    /// A hold on the gate while `project`'s lines wait for its bind,
    /// counted as a hold in the same step as a running.
    pub(super) fn hold(gate: &Arc<Gate>, project: ProjectId) -> Self {
        gate.enter_as(true);
        Self {
            gate: Arc::clone(gate),
            project,
            lines: Vec::new(),
            hold: true,
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.gate.lines_ended(self.project, &self.lines);
        self.gate.leave_as(self.hold);
    }
}

/// One project's quit job, from the step that takes its lines until it
/// ends, run or dropped unrun: its project busy for every quit flush on the
/// gate, its lines counted running, so a panic or a thread refused ends
/// them too.
pub(super) struct QuitJob {
    /// Dropped after the project is no longer busy, so a quit's loop wakes
    /// to a project it may start again.
    running: Running,
}

impl QuitJob {
    /// Called under the `after_quit` lock, so no quit sees the lines gone
    /// before they count.
    fn enter(gate: &Arc<Gate>, project: ProjectId, lines: &[Collected]) -> Self {
        (gate
            .quit_busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner))
        .insert(project);
        #[cfg(test)]
        gate.count_quit_job(project, true);
        let ids = lines.iter().map(|line| line.item.id).collect();
        Self {
            running: Running::enter(gate, project, ids),
        }
    }
}

impl Drop for QuitJob {
    fn drop(&mut self) {
        let (gate, project) = (&self.running.gate, self.running.project);
        #[cfg(test)]
        gate.count_quit_job(project, false);
        (gate
            .quit_busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner))
        .remove(&project);
    }
}
