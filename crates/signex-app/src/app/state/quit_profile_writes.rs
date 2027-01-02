//! The rule-profile writes a quit waited for that did not save (#4269). The
//! Exit confirm lists them, and the next quit tries them again before it
//! asks. The run's result goes to the wait through a [`ResultSlot`], so the
//! wait can give up while the run is stuck and still learn later how it
//! ended.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::app::core::checks::missing_profile_changes::{MissingChange, MissingChanges};
use crate::app::core::checks::profile_writes::{OrderedWrite, ProfileWriteTarget, QueuedWrite};
use crate::app::rule_profile_ui::EndedWrites;

/// One profile write a quit waited for: its queue key, its place in the
/// order, and the write itself, so a later quit can try it again.
#[derive(Debug, Clone)]
pub struct QuitProfileWrite {
    pub key: String,
    pub seq: u64,
    pub write: QueuedWrite,
}

impl QuitProfileWrite {
    /// Which file the write goes to.
    pub fn target(&self) -> ProfileWriteTarget {
        self.write.target()
    }

    /// The library profile's name as the person typed it; `None` for the
    /// machine's rules (`User Default`).
    pub fn profile_name(&self) -> Option<&str> {
        match &self.write {
            QueuedWrite::ProfileEdit { name, .. } => Some(name),
            QueuedWrite::UserDefault(_) => None,
        }
    }
}

/// How a write a quit waited for did not save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSavedAtQuit {
    /// It ended without saving.
    Failed,
    /// It was still running at the wait's limit; it may still land.
    StillRunning,
}

/// The writes quits waited for that did not save, and whether the Exit
/// confirm is asking about them.
#[derive(Debug, Clone, Default)]
pub struct QuitProfileWrites {
    /// Each write that did not save, with how, oldest first.
    pub rows: Vec<(QuitProfileWrite, NotSavedAtQuit)>,
    /// The Exit confirm lists the rows. Cancel ends it, and the next quit
    /// tries them again before it asks.
    pub asking: bool,
    /// The writes Discard All gave up: the quit under way does not wait for
    /// them again (its flush still does, with its limit). A write made since
    /// is waited for.
    pub discarded: Vec<u64>,
    /// The rows Discard All was answered for. They are not listed again in
    /// this quit, and are given up when it can no longer be called off; the
    /// next quit lists them again (#4567).
    pub agreed: Vec<(QuitProfileWrite, NotSavedAtQuit)>,
    /// A quit's wait runs; a second quit request does not start another.
    pub waiting: bool,
    /// The writes this quit already waited for. The queue lists a write
    /// until its worker reports, so the quit going on after its wait does
    /// not wait for them again.
    pub waited: Vec<u64>,
}

/// A run of profile writes a quit waited for, and what came of it: what the
/// wait got, or, from a run the wait gave up on, the run's own late result.
#[derive(Debug, Clone)]
pub struct ProfileQuitRun {
    pub writes: Vec<QuitProfileWrite>,
    pub got: Collected<Result<EndedWrites, String>>,
    /// When the wait gave up: how each write that had ended by then ended.
    /// Empty otherwise.
    pub ended_by_limit: EndedWrites,
    /// How long the wait waited at most.
    pub limit: std::time::Duration,
}

impl ProfileQuitRun {
    /// The writes still running when the wait gave up; none when it did not.
    pub fn still_running(&self) -> Vec<QuitProfileWrite> {
        if !matches!(self.got, Collected::GaveUp) {
            return Vec::new();
        }
        let ended = |write: &&QuitProfileWrite| {
            (self.ended_by_limit.0.iter()).any(|end| end.seq == write.seq)
        };
        (self.writes.iter())
            .filter(|write| !ended(write))
            .cloned()
            .collect()
    }
}

impl QuitProfileWrites {
    /// Whether the Exit confirm lists rule-profile writes now.
    pub fn is_asking(&self) -> bool {
        self.asking && !self.rows.is_empty()
    }

    /// A new quit starts: an earlier Discard All no longer holds, and the
    /// writes are waited for again.
    pub fn start_quit(&mut self) {
        self.agreed.append(&mut self.rows);
        self.rows = std::mem::take(&mut self.agreed);
        self.discarded.clear();
        self.waited.clear();
    }

    /// Discard All was answered: the rows the Exit confirm listed are agreed
    /// to go. Rows it did not list stay, to be tried again and asked about.
    pub fn agree_to_discard(&mut self) {
        if self.is_asking() {
            self.discarded.extend(self.rows.iter().map(|(w, _)| w.seq));
            self.agreed.append(&mut self.rows);
        }
        self.asking = false;
    }

    /// A late run of a write agreed to go ended, `failed` or landed: whether
    /// `seq` is one.
    fn record_agreed(&mut self, seq: u64, failed: bool) -> bool {
        let Some(at) = self.agreed.iter().position(|(row, _)| row.seq == seq) else {
            return false;
        };
        if failed {
            self.agreed[at].1 = NotSavedAtQuit::Failed;
        } else {
            self.agreed.remove(at);
        }
        true
    }

    /// A run of `writes` ended: those whose order number is in `failed` did
    /// not save, every other one did (it landed, or another runner landed
    /// it), so its row goes.
    pub fn record_run(&mut self, writes: &[QuitProfileWrite], failed: &[u64]) {
        for write in writes {
            if self.record_agreed(write.seq, failed.contains(&write.seq)) {
                continue;
            }
            self.rows.retain(|(row, _)| row.seq != write.seq);
            if failed.contains(&write.seq) {
                self.rows.push((write.clone(), NotSavedAtQuit::Failed));
            }
        }
    }

    /// The wait for `writes` gave up while they ran: each one not already
    /// listed is listed as still running.
    pub fn record_timed_out(&mut self, writes: &[QuitProfileWrite]) {
        for write in writes {
            if !self.rows.iter().any(|(row, _)| row.seq == write.seq) {
                self.rows
                    .push((write.clone(), NotSavedAtQuit::StillRunning));
            }
        }
    }

    /// List the missing library-profile changes too (#4220): they live only
    /// in memory, so a quit must not close over them without a word. A
    /// failed edit row whose change is no longer missing (it was saved, or
    /// dropped) goes; each missing change not listed yet, not given up by
    /// Discard All, and not queued again (the same edit, made later, is in
    /// `queued`) is listed as failed.
    pub fn list_missing(&mut self, missing: &MissingChanges, queued: &[OrderedWrite]) {
        self.rows.retain(|(row, how)| {
            *how != NotSavedAtQuit::Failed
                || row.target() != ProfileWriteTarget::LibraryProfile
                || missing.get(row.seq).is_some()
        });
        let again = |change: &MissingChange| {
            queued.iter().any(|write| {
                write.key == change.key
                    && write.seq > change.seq
                    && matches!(write.write, QueuedWrite::ProfileEdit { edit, .. } if edit == change.edit)
            })
        };
        for change in missing.all() {
            let listed = self.rows.iter().any(|(row, _)| row.seq == change.seq);
            if listed || self.discarded.contains(&change.seq) || again(change) {
                continue;
            }
            let write = QuitProfileWrite {
                key: change.key.clone(),
                seq: change.seq,
                write: QueuedWrite::ProfileEdit {
                    name: change.name.clone(),
                    edit: change.edit,
                },
            };
            self.rows.push((write, NotSavedAtQuit::Failed));
        }
    }

    /// Take the writes that failed and `may_run_again` allows, for a quit to
    /// run them again. The others stay listed: a failed one that may not run
    /// again, and the ones still running (the queue still holds them).
    pub fn take_failed(
        &mut self,
        may_run_again: impl Fn(&QuitProfileWrite) -> bool,
    ) -> Vec<QuitProfileWrite> {
        let (failed, kept) = std::mem::take(&mut self.rows)
            .into_iter()
            .partition(|(write, how)| *how == NotSavedAtQuit::Failed && may_run_again(write));
        self.rows = kept;
        failed.into_iter().map(|(write, _)| write).collect()
    }
}

/// A worker's result, handed to a wait that may give up before it comes.
/// Whichever side comes second reports it: the wait when the result was in
/// time, the worker when the wait had given up.
#[derive(Debug)]
pub struct ResultSlot<T>(Arc<Mutex<Handed<T>>>);

impl<T> Clone for ResultSlot<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for ResultSlot<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Handed::Waiting)))
    }
}

#[derive(Debug)]
enum Handed<T> {
    Waiting,
    Done(T),
    GaveUp,
}

/// What the wait got.
#[derive(Debug, Clone, PartialEq)]
pub enum Collected<T> {
    /// The worker's result, in time.
    Ran(T),
    /// The worker ended in time without a result (it panicked). Its panic can
    /// still reach the slot after the wait, so a late `Ran(Err)` may follow.
    Lost,
    /// The worker was still running at the limit; it reports itself.
    GaveUp,
}

impl<T> ResultSlot<T> {
    fn lock(&self) -> MutexGuard<'_, Handed<T>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The worker's result. `Some`: the wait gave up first, so the worker
    /// reports it itself.
    pub fn deliver(&self, value: T) -> Option<T> {
        let mut handed = self.lock();
        if matches!(*handed, Handed::GaveUp) {
            return Some(value);
        }
        *handed = Handed::Done(value);
        None
    }

    /// The wait is over; `ended` says whether the worker ended in time. A
    /// result not handed over by now is the worker's to report.
    pub fn collect(&self, ended: bool) -> Collected<T> {
        match std::mem::replace(&mut *self.lock(), Handed::GaveUp) {
            Handed::Done(value) => Collected::Ran(value),
            Handed::Waiting if ended => Collected::Lost,
            Handed::Waiting | Handed::GaveUp => Collected::GaveUp,
        }
    }
}

#[cfg(test)]
#[path = "quit_profile_writes_tests.rs"]
mod tests;
