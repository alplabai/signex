//! What the quit and a project's close write of the lines that had not
//! started (IO grant series S4), within one time limit in total (#4223,
//! Hakan 2026-12-22). From its start the appends they cover stop a little
//! before its end: the sink writes nothing after that. A line whose turn
//! did not come by then is not written and said so; a write that began and
//! whose answer did not come is said as not confirmed; none is tried
//! again. See
//! `docs/AGENT_JOURNALS.md`, "Writing".

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::append::Journal;
use super::gate::{Collected, Gate, NextCollected, Running};
use super::queue::Lane;
use super::queue::{Queued, append_within, ids_of, said_of};
use super::said::{UNCONFIRMED, not_written};
use crate::app::ProjectId;
use crate::io_ports::TimeLimit;
use crate::io_ports::worker::with_side_jobs;

/// How long the quit path waits for the journal, in total.
pub(crate) const QUIT_WAIT: Duration = Duration::from_secs(10);

/// How long a project's close waits for its journal, in total, before its
/// folder is released.
pub(crate) const CLOSE_WAIT: Duration = Duration::from_secs(10);

/// How long before the end of a flush's limit its appends stop, at most
/// half the limit: a write blocked on the lock gives up while the flush
/// still waits for it, so its line is said as not written, not as a write
/// still running.
const APPEND_MARGIN: Duration = Duration::from_millis(500);

/// When the appends `deadline` (of `limit`) covers stop: [`APPEND_MARGIN`]
/// before it ends.
fn appends_stop(deadline: &TimeLimit, limit: Duration) -> Instant {
    let ends = deadline.ends_at();
    ends.checked_sub(APPEND_MARGIN.min(limit / 2))
        .unwrap_or(ends)
}

/// What the quit path writes: the lines that had not started, collected in
/// its gate, each after its project's earlier lines.
pub(crate) struct QuitFlush {
    pub(super) gate: Arc<Gate>,
}

impl QuitFlush {
    /// Is there nothing to wait for and nothing to write?
    #[cfg(test)]
    pub(crate) fn is_idle(&self) -> bool {
        !self.gate.has_collected() && self.gate.is_idle()
    }

    /// [`Self::run_within`] [`QUIT_WAIT`]; the app runs it within
    /// `quit_journal_wait`, which a test shortens.
    #[cfg(test)]
    pub(crate) fn run(self) -> Vec<String> {
        self.run_within(QUIT_WAIT)
    }

    /// Write the lines collected (the taken ones and those queued after),
    /// one job per project at a time, each line once its project's lines
    /// with a lower id have ended, and count it ended (so a close of its
    /// project waits for it, not for this flush), until none is left and no
    /// write runs, its own included. All within `limit`, the projects side
    /// by side, so one project's blocked journal does not use up another's
    /// time. What could not be written, each said once.
    pub(crate) fn run_within(self, limit: Duration) -> Vec<String> {
        let deadline = TimeLimit::starting(limit);
        self.gate.cut_all(appends_stop(&deadline, limit));
        let (gate, deadline_ref) = (&self.gate, &deadline);
        let busy = Mutex::new(HashSet::new());
        let answers = Mutex::new(Vec::new());
        let mut said = Vec::new();
        let mut timed_out = with_side_jobs(|side| {
            loop {
                let is_busy = |project| lock(&busy).contains(&project);
                match gate.next_collected(deadline_ref, is_busy) {
                    NextCollected::Lines(lines) => {
                        let unstarted: Vec<_> = (lines.iter())
                            .map(|line| (line.folder.clone(), line.item.journal))
                            .collect();
                        let job = QuitJob::enter(gate, &busy, &lines);
                        let started = side.spawn(&answers, move || {
                            let said = write_batch(gate, lines, deadline_ref, limit);
                            drop(job);
                            said
                        });
                        // Refused, the job was dropped unrun: its lines
                        // ended, none of them began.
                        if !started {
                            let why = "the quit could not start its journal write";
                            said.extend(unstarted.iter().map(|(f, j)| not_written(f, *j, why)));
                        }
                    }
                    NextCollected::Closed => break false,
                    NextCollected::TimedOut => break true,
                }
            }
        });
        for answer in answers.into_inner().unwrap_or_else(PoisonError::into_inner) {
            match answer {
                Ok((late, lines)) => {
                    timed_out |= late;
                    said.extend(lines);
                }
                Err(error) => said.push(format!(
                    "{UNCONFIRMED}: the journal flush at quit did not finish: {error}"
                )),
            }
        }
        for line in self.gate.close_after_quit() {
            self.gate.lines_ended(line.project, &[line.item.id]);
            let why = late_for(limit, "quit");
            said.push(not_written(&line.folder, line.item.journal, &why));
        }
        for (folder, journal) in self.gate.end_bind_waits() {
            let why = format!(
                "its project's bind did not answer within the {} s the quit waits for the journal",
                limit.as_secs()
            );
            said.push(not_written(&folder, journal, &why));
        }
        let mut failures = Vec::new();
        // Only a write that began is not confirmed; a bind still waited
        // for began none.
        if timed_out && self.gate.writes_running() {
            failures.push(format!(
                "{UNCONFIRMED}: a journal write was still running after {} s at quit",
                limit.as_secs()
            ));
        }
        failures.extend(self.gate.take_handed());
        // What closes said that their answers have not said yet.
        failures.extend(self.gate.kept.take());
        failures.extend(said);
        failures
    }

    /// This flush and `other`, a flush of a queue that shares this one's gate
    /// ([`super::queue::JournalQueue::sharing_gate`]): one flush, both
    /// queues' lines collected in that gate.
    pub(crate) fn and(self, other: Self) -> Self {
        debug_assert!(Arc::ptr_eq(&self.gate, &other.gate), "a gate of its own");
        self
    }
}

/// The lock on the set of projects with a quit job running.
fn lock(busy: &Mutex<HashSet<ProjectId>>) -> MutexGuard<'_, HashSet<ProjectId>> {
    busy.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One project's quit job, from before its thread starts until it ends,
/// run or dropped unrun: its project busy, its lines counted running, so a
/// panic or a thread refused ends them too.
struct QuitJob<'a> {
    busy: &'a Mutex<HashSet<ProjectId>>,
    project: ProjectId,
    /// Dropped after the project is no longer busy, so the quit's loop
    /// wakes to a project it may start again.
    _running: Running,
    #[cfg(test)]
    gate: Arc<Gate>,
}

impl<'a> QuitJob<'a> {
    /// The job for `lines`, one project's, not empty.
    fn enter(gate: &Arc<Gate>, busy: &'a Mutex<HashSet<ProjectId>>, lines: &[Collected]) -> Self {
        let project = lines[0].project;
        lock(busy).insert(project);
        #[cfg(test)]
        gate.count_quit_job(project, true);
        let ids = lines.iter().map(|line| line.item.id).collect();
        Self {
            busy,
            project,
            _running: Running::enter(gate, project, ids),
            #[cfg(test)]
            gate: Arc::clone(gate),
        }
    }
}

impl Drop for QuitJob<'_> {
    fn drop(&mut self) {
        #[cfg(test)]
        self.gate.count_quit_job(self.project, false);
        lock(self.busy).remove(&self.project);
    }
}

/// Write one project's collected `lines`, in id order, each once its
/// project's lines with a lower id have ended, within `deadline`. Whether
/// a wait ran out, and what is said.
fn write_batch(
    gate: &Gate,
    lines: Vec<Collected>,
    deadline: &TimeLimit,
    limit: Duration,
) -> (bool, Vec<String>) {
    let mut late = false;
    let mut said = Vec::new();
    for Collected {
        project,
        folder,
        item,
    } in lines
    {
        let id = item.id;
        let in_turn = gate.wait_turn(project, id, deadline.left());
        late |= !in_turn;
        let lines = write_or_say(&folder, vec![item], in_turn, deadline, limit, "quit");
        said.extend(lines.into_iter().map(|(_, said)| said));
        gate.lines_ended(project, &[id]);
    }
    (late, said)
}

/// Why a line whose turn did not come within `limit` of the `at` (close,
/// quit) was not written.
fn late_for(limit: Duration, at: &str) -> String {
    format!(
        "its turn did not come within the {} s the {at} waits for the journal",
        limit.as_secs()
    )
}

/// Append `batch` in order while `deadline` allows, or none of it when the
/// writes before it had not ended (`in_turn` false); each line not handed
/// to the sink is said as not written. What is said of each line, once,
/// with the line's journal.
fn write_or_say(
    folder: &Path,
    batch: Vec<Queued>,
    in_turn: bool,
    deadline: &TimeLimit,
    limit: Duration,
    at: &str,
) -> Vec<(Journal, String)> {
    let late = || late_for(limit, at);
    (batch.into_iter())
        .filter_map(|item| {
            let journal = item.journal;
            let left = deadline.left();
            let said = if !in_turn || left.is_zero() {
                Some(not_written(folder, journal, &late()))
            } else {
                said_of(folder, journal, append_within(item, left))
            };
            said.map(|said| (journal, said))
        })
        .collect()
}

/// What one project's close writes before its folder is released: the
/// project's lines that had not started, after its own writes in flight
/// are done. Another project's writes are neither waited for nor counted.
pub(crate) struct CloseFlush {
    pub(super) gate: Arc<Gate>,
    pub(super) project: ProjectId,
    pub(super) folder: PathBuf,
    /// The lines written once those in flight are: every line queued
    /// before the close but the ones taken here.
    pub(super) in_flight: Vec<u64>,
    pub(super) lines: Vec<Queued>,
    /// Keeps the quit waiting until this flush has run.
    pub(super) _running: Running,
}

impl CloseFlush {
    /// The folder of the project closing.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// [`Self::run_by_lane_within`], all said together, and claimed as the
    /// close's answer claims it.
    #[cfg(test)]
    pub(crate) fn run_within(self, limit: Duration) -> Vec<String> {
        let gate = Arc::clone(&self.gate);
        let said = self.run_by_lane_within(limit, true);
        if let Some(ticket) = said.kept {
            gate.kept.claim(ticket, Lane::Records);
            gate.kept.claim(ticket, Lane::Admission);
        }
        said.records.into_iter().chain(said.admission).collect()
    }

    /// Wait for the project's writes in flight, then write its lines that
    /// had not started, in order, under the stamps they were queued with;
    /// all within `limit`. What could not be written, each said once, by
    /// the lane of its line (the admission lines with the others unless
    /// `admission_apart`); a wait that ran out is said too. What it says
    /// is kept in the gate before the quit stops waiting for it, so a quit
    /// that ends before the close's answer is handled says it.
    pub(crate) fn run_by_lane_within(
        mut self,
        limit: Duration,
        admission_apart: bool,
    ) -> CloseSaid {
        let deadline = TimeLimit::starting(limit);
        self.gate.cut(self.project, appends_stop(&deadline, limit));
        let mut failures = Vec::new();
        let in_flight = [(self.project, std::mem::take(&mut self.in_flight))];
        let in_turn = self.gate.wait_lines_ended(&in_flight, deadline.left());
        if !in_turn {
            failures.push(format!(
                "{UNCONFIRMED} for the project in {}: a journal write was still running after \
                 {} s at its close",
                self.folder.display(),
                limit.as_secs()
            ));
        }
        let taken = ids_of(&self.lines);
        let lines = write_or_say(&self.folder, self.lines, in_turn, &deadline, limit, "close");
        self.gate.lines_ended(self.project, &taken);
        let mut admission = Vec::new();
        for (journal, said) in lines {
            match Lane::of_journal(journal) {
                Lane::Admission if admission_apart => admission.push(said),
                Lane::Records | Lane::Admission => failures.push(said),
            }
        }
        let kept = Some(self.gate.kept.keep(&failures, &admission));
        CloseSaid {
            records: failures,
            admission,
            kept,
        }
    }
}

/// What a close's flush says: of the edit and access lines (and a wait
/// that ran out), each; of the admission lines, kept apart, as the window
/// says them once per failure run (#4224).
#[derive(Default)]
pub(crate) struct CloseSaid {
    pub(crate) records: Vec<String>,
    pub(crate) admission: Vec<String>,
    /// Its ticket in the gate's kept lines, which its answer claims.
    pub(crate) kept: Option<u64>,
}
