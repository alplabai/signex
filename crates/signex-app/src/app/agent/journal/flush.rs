//! What the quit and a project's close write of the lines that had not
//! started (IO grant series S4), within one time limit in total (#4223,
//! Hakan 2026-12-22). From its start the appends they cover stop a little
//! before its end: the sink writes nothing after that. A line whose turn
//! did not come by then is not written and said so; a write that began and
//! whose answer did not come is said as not confirmed; none is tried
//! again. See
//! `docs/AGENT_JOURNALS.md`, "Writing".

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use super::append::Journal;
use super::gate::{Gate, Running};
use super::queue::Lane;
use super::queue::{Queued, append_within, ids_of, said_of};
use super::said::{UNCONFIRMED, not_written};
use crate::app::ProjectId;
use crate::io_ports::TimeLimit;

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

/// What the quit path writes: the lines that had not started, after the
/// writes in flight are done.
pub(crate) struct QuitFlush {
    pub(super) gate: Arc<Gate>,
    pub(super) lines: Vec<(ProjectId, PathBuf, Vec<Queued>)>,
    /// The drain tasks (both queues) each project whose lines were taken
    /// had running then: its taken lines wait for these, and only these.
    pub(super) live: HashMap<ProjectId, Vec<u64>>,
}

impl QuitFlush {
    /// Is there nothing to wait for and nothing to write?
    #[cfg(test)]
    pub(crate) fn is_idle(&self) -> bool {
        self.lines.is_empty()
            && *self
                .gate
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                == 0
    }

    /// [`Self::run_within`] [`QUIT_WAIT`].
    pub(crate) fn run(self) -> Vec<String> {
        self.run_within(QUIT_WAIT)
    }

    /// Write each project's taken lines in order once its writes in flight
    /// at the take have ended, and count them ended (so a close of it waits
    /// for them, not for this flush); then wait for every write still
    /// running. All within `limit`, the projects side by side, so one
    /// project's blocked journal does not use up another's time. What
    /// could not be written, each said once.
    pub(crate) fn run_within(self, limit: Duration) -> Vec<String> {
        let deadline = TimeLimit::starting(limit);
        self.gate.cut_all(appends_stop(&deadline, limit));
        let (mut timed_out, mut said) =
            write_side_by_side(&self.gate, self.lines, &self.live, &deadline, limit);
        // The lines queued after the take, behind it, in turn, until none
        // is left and no write runs (#4229).
        loop {
            let running = (self.gate.running.lock()).unwrap_or_else(PoisonError::into_inner);
            let (running, wait) = (self.gate.idle)
                .wait_timeout_while(running, deadline.left(), |running| *running > 0)
                .unwrap_or_else(PoisonError::into_inner);
            // Let go before the collected lines are asked for: that asks
            // for this lock too.
            drop(running);
            if wait.timed_out() {
                timed_out = true;
                break;
            }
            let Some(collected) = self.gate.collected_or_close() else {
                break;
            };
            let lines = collected
                .into_iter()
                .map(|(project, folder, item)| (project, folder, vec![item]))
                .collect();
            let (late, lines) =
                write_side_by_side(&self.gate, lines, &HashMap::new(), &deadline, limit);
            timed_out |= late;
            said.extend(lines);
        }
        for (project, folder, item) in self.gate.close_after_quit() {
            self.gate.lines_ended(project, &[item.id]);
            said.push(not_written(&folder, item.journal, &late_for(limit, "quit")));
        }
        let mut failures = Vec::new();
        if timed_out {
            failures.push(format!(
                "{UNCONFIRMED}: a journal write was still running after {} s at quit",
                limit.as_secs()
            ));
        }
        failures.extend(self.gate.take_handed());
        failures.extend(said);
        failures
    }

    /// This flush and `other`, a flush of a queue that shares this one's gate
    /// ([`super::queue::JournalQueue::sharing_gate`]): one wait, then both
    /// queues' lines.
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

/// Write `lines`, each project's in order once its writes in `live` have
/// ended, the projects side by side, within `deadline`. Whether a wait ran
/// out, and what is said.
fn write_side_by_side(
    gate: &Gate,
    lines: Vec<(ProjectId, PathBuf, Vec<Queued>)>,
    live: &HashMap<ProjectId, Vec<u64>>,
    deadline: &TimeLimit,
    limit: Duration,
) -> (bool, Vec<String>) {
    let jobs: Vec<_> = (by_project(lines).into_iter())
        .map(|(project, batches)| {
            let tickets = live.get(&project).cloned().unwrap_or_default();
            move || flush_project(gate, project, &tickets, batches, deadline, limit)
        })
        .collect();
    let mut timed_out = false;
    let mut said = Vec::new();
    for flushed in crate::io_ports::worker::run_side_by_side(jobs) {
        match flushed {
            Ok((late, lines)) => {
                timed_out |= late;
                said.extend(lines);
            }
            Err(error) => said.push(format!(
                "{UNCONFIRMED}: the journal flush at quit did not finish: {error}"
            )),
        }
    }
    (timed_out, said)
}

/// Why a line whose turn did not come within `limit` of the `at` (close,
/// quit) was not written.
fn late_for(limit: Duration, at: &str) -> String {
    format!(
        "its turn did not come within the {} s the {at} waits for the journal",
        limit.as_secs()
    )
}

/// The taken lines by project instance, in the order they were taken.
fn by_project(
    lines: Vec<(ProjectId, PathBuf, Vec<Queued>)>,
) -> Vec<(ProjectId, Vec<(PathBuf, Vec<Queued>)>)> {
    let mut grouped: Vec<(ProjectId, Vec<(PathBuf, Vec<Queued>)>)> = Vec::new();
    for (project, folder, batch) in lines {
        match grouped.iter_mut().find(|(owner, _)| *owner == project) {
            Some((_, batches)) => batches.push((folder, batch)),
            None => grouped.push((project, vec![(folder, batch)])),
        }
    }
    grouped
}

/// One project's share of the quit: its taken lines, once its writes in
/// flight at the take (`tickets`) have ended, within `deadline`. Whether
/// that wait ran out, and what is said.
fn flush_project(
    gate: &Gate,
    project: ProjectId,
    tickets: &[u64],
    batches: Vec<(PathBuf, Vec<Queued>)>,
    deadline: &TimeLimit,
    limit: Duration,
) -> (bool, Vec<String>) {
    let ready = gate.wait_ended(project, tickets, deadline.left());
    let mut said = Vec::new();
    for (folder, batch) in batches {
        let taken = ids_of(&batch);
        let lines = write_or_say(&folder, batch, ready, deadline, limit, "quit");
        said.extend(lines.into_iter().map(|(_, said)| said));
        gate.lines_ended(project, &taken);
    }
    (!ready, said)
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
    pub(super) in_flight: u64,
    pub(super) lines: Vec<Queued>,
    /// Keeps the quit waiting until this flush has run.
    pub(super) _running: Running,
}

impl CloseFlush {
    /// The folder of the project closing.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// [`Self::run_by_lane_within`] [`CLOSE_WAIT`].
    pub(crate) fn run(self) -> CloseSaid {
        self.run_by_lane_within(CLOSE_WAIT)
    }

    /// [`Self::run_by_lane_within`], all said together.
    #[cfg(test)]
    pub(crate) fn run_within(self, limit: Duration) -> Vec<String> {
        let CloseSaid { records, admission } = self.run_by_lane_within(limit);
        records.into_iter().chain(admission).collect()
    }

    /// Wait for the project's writes in flight, then write its lines that
    /// had not started, in order, under the stamps they were queued with;
    /// all within `limit`. What could not be written, each said once, by
    /// the lane of its line; a wait that ran out is said too.
    pub(crate) fn run_by_lane_within(self, limit: Duration) -> CloseSaid {
        let deadline = TimeLimit::starting(limit);
        self.gate.cut(self.project, appends_stop(&deadline, limit));
        let mut failures = Vec::new();
        let in_turn = self
            .gate
            .wait_written(&[(self.project, self.in_flight)], deadline.left());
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
                Lane::Records => failures.push(said),
                Lane::Admission => admission.push(said),
            }
        }
        CloseSaid {
            records: failures,
            admission,
        }
    }
}

/// What a close's flush says: of the edit and access lines (and a wait
/// that ran out), each; of the admission lines, kept apart, as the window
/// says them once per failure run (#4224).
pub(crate) struct CloseSaid {
    pub(crate) records: Vec<String>,
    pub(crate) admission: Vec<String>,
}
