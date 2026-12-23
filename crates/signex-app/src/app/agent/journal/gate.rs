//! The gate both journal queues count on (#2253, IO grant series S4): the
//! drain tasks running, the lines of each project instance queued and
//! ended, the tickets of the drain tasks still running, and the cutoff
//! its appends stop at (#4223). What the quit, a close and a commit's mark
//! wait on. See `docs/AGENT_JOURNALS.md`, "Writing".

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use signex_io::AppendCutoff;

use crate::app::ProjectId;

/// How many drain tasks are running or about to, and the way to wait for none.
#[derive(Default)]
pub(super) struct Gate {
    pub(super) running: Mutex<usize>,
    pub(super) idle: Condvar,
    /// Per project instance: lines put on the queue, and lines whose write
    /// has ended (done, failed or abandoned). What a `JournalMark` and a
    /// close wait on.
    pub(super) lines: Mutex<HashMap<ProjectId, Lines>>,
    written: Condvar,
    cutoffs: Mutex<Cutoffs>,
}

pub(super) struct Lines {
    pub(super) folder: PathBuf,
    pub(super) pushed: u64,
    pub(super) written: u64,
    /// The last ticket given to a drain task of this project.
    tickets: u64,
    /// The tickets of its drain tasks still running: what a quit that
    /// takes the project's lines waits on, and nothing begun after.
    pub(super) live: Vec<u64>,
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
    /// One more running, which the quit waits for.
    pub(super) fn enter(&self) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }

    /// One running fewer; the quit wakes to look again.
    pub(super) fn leave(&self) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.idle.notify_all();
    }

    /// One more line of `project` in `folder` put on a queue, or waiting
    /// for its bind to be.
    pub(super) fn count_pushed(&self, project: ProjectId, folder: &Path) {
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

    /// Wait, at most `limit`, until none of `tickets` of `project` is still
    /// running. `false` when the time ran out first.
    pub(super) fn wait_ended(&self, project: ProjectId, tickets: &[u64], limit: Duration) -> bool {
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        let (_lines, wait) = self
            .written
            .wait_timeout_while(lines, limit, |lines| {
                lines
                    .get(&project)
                    .is_some_and(|counted| counted.live.iter().any(|live| tickets.contains(live)))
            })
            .unwrap_or_else(PoisonError::into_inner);
        !wait.timed_out()
    }

    pub(super) fn count_written(&self, project: ProjectId, lines: usize) {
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
    pub(super) fn wait_written(&self, targets: &[(ProjectId, u64)], limit: Duration) -> bool {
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

    /// What the drain tasks handed to the quit, taken once.
    pub(super) fn take_handed(&self) -> Vec<String> {
        let mut cutoffs = self.cutoffs.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut cutoffs.handed)
    }
}

/// Counts a drain task for as long as it lives, and its lines as ended when
/// it is dropped, whether they were written, the write panicked or the task
/// was never run.
pub(super) struct Running {
    pub(super) gate: Arc<Gate>,
    pub(super) project: ProjectId,
    lines: usize,
    /// A task carrying lines has one; a hold or a close's flush has none.
    ticket: Option<u64>,
}

impl Running {
    pub(super) fn enter(gate: &Arc<Gate>, project: ProjectId, lines: usize) -> Self {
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
