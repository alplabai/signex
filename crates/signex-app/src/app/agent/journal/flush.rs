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
use std::sync::{Arc, Mutex, PoisonError};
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

    /// [`Self::run_within`] [`QUIT_WAIT`]; the app runs it within
    /// `quit_journal_wait`, which a test shortens.
    #[cfg(test)]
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
        let gate = &self.gate;
        let (deadline_ref, live) = (&deadline, &self.live);
        let answers = Mutex::new(Vec::new());
        let mut timed_out = with_side_jobs(|side| {
            for (project, batches) in by_project(self.lines) {
                let tickets = live.get(&project).cloned().unwrap_or_default();
                side.spawn(&answers, move || {
                    flush_project(gate, project, &tickets, batches, deadline_ref, limit)
                });
            }
            // The lines queued after the take, each once its own project's
            // earlier lines have ended, until none is left and no write runs
            // (#4229).
            loop {
                match gate.next_collected(deadline_ref) {
                    NextCollected::Lines(lines) => {
                        for line in lines {
                            side.spawn(&answers, move || {
                                write_collected(gate, line, deadline_ref, limit)
                            });
                        }
                    }
                    NextCollected::Closed => break false,
                    NextCollected::TimedOut => break true,
                }
            }
        });
        let mut said = Vec::new();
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

/// Write a line collected for the quit once its project's lines before it
/// (fixed when it was collected) have ended, within `deadline`. Whether
/// that wait ran out, and what is said.
fn write_collected(
    gate: &Gate,
    line: Collected,
    deadline: &TimeLimit,
    limit: Duration,
) -> (bool, Vec<String>) {
    let Collected {
        project,
        folder,
        item,
        earlier,
    } = line;
    let in_turn = gate.wait_lines_ended(&[(project, earlier)], deadline.left());
    let id = item.id;
    let said = write_or_say(&folder, vec![item], in_turn, deadline, limit, "quit");
    gate.lines_ended(project, &[id]);
    (!in_turn, said.into_iter().map(|(_, said)| said).collect())
}

/// Why a line whose turn did not come within `limit` of the `at` (close,
/// quit) was not written.
fn late_for(limit: Duration, at: &str) -> String {
    format!(
        "its turn did not come within the {} s the {at} waits for the journal",
        limit.as_secs()
    )
}

/// One project's taken lines: each batch with the folder it was taken in.
type Batches = Vec<(PathBuf, Vec<Queued>)>;

/// The taken lines by project instance, in the order they were taken.
fn by_project(lines: Vec<(ProjectId, PathBuf, Vec<Queued>)>) -> Vec<(ProjectId, Batches)> {
    let mut grouped: Vec<(ProjectId, Batches)> = Vec::new();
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
    batches: Batches,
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
