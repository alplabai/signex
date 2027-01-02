//! The board job (#3971): a board's pour fills, ratsnest lines and
//! connection counts worked out off the update loop, one job per board
//! revision. `update` starts it ([`PcbRatsnest::start_job`]), the blocking
//! pool runs [`BoardJob::run`], and its message lands it
//! ([`PcbRatsnest::land_job`]): installed when its board revision is still
//! the one in view, else dropped but for its counts.
//!
//! Revisions are one global counter that never repeats (`pcb_revision`), so
//! a revision is the job's generation: no result can match a later state.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pcb_geom::{ConnectionCounts, EdgeGaps, RatLine, ZoneFills};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::pcb_board_job_slot::{JobTicket, Slot};
use super::pcb_ratsnest::{PcbRatsnest, RatsnestKey};
use super::queries::CountingQuery;
use crate::app::agent::WaitingCommand;

/// The board and fills last installed, and the edge gaps those fills keep
/// (#4299): what the next job refills from.
pub(crate) type RefillBase = (Arc<PcbBoard>, Arc<ZoneFills>, Arc<EdgeGaps>);

/// One job's input: a copy of the board, the refill base (the board and
/// fills last installed) and the edge gaps the pours keep, all plain data.
pub(crate) struct BoardJob {
    /// Which job this is, as [`PcbRatsnest::land_job`] is told it.
    id: u64,
    board: PcbBoard,
    base: Option<RefillBase>,
    gaps: EdgeGaps,
}

impl BoardJob {
    /// The job of `board`, its pours keeping no edge gap until
    /// [`Self::keeping_edges`].
    pub(crate) fn new(board: PcbBoard, base: Option<RefillBase>) -> Self {
        Self {
            id: 0,
            board,
            base,
            gaps: EdgeGaps::none(),
        }
    }

    /// The job with each pour kept the board-edge clearance `gaps` gives it
    /// (#4299, `DrcRules::pour_edge_gaps`). A base whose fills keep other
    /// gaps is dropped: every pour fills again.
    pub(crate) fn keeping_edges(self, gaps: EdgeGaps) -> Self {
        let base = (self.base).filter(|(_, _, kept)| **kept == gaps);
        Self { base, gaps, ..self }
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// The work: refill from the base or fill whole, then the ratsnest
    /// through those fills, then the counts (`pcb_geom::fills_and_rats_on`),
    /// on the helper threads the checks use (#4139).
    pub(crate) fn run(self) -> BoardWorked {
        let base = (self.base.as_ref()).map(|(board, fills, _)| (&**board, &**fills));
        let workers = crate::io_ports::cores::checks();
        let found =
            pcb_geom::fills_and_rats_keeping_edges_on(&self.board, base, &self.gaps, workers);
        BoardWorked {
            fills: Arc::new(found.fills),
            lines: found.lines,
            counts: found.counts,
            board: Arc::new(self.board),
            gaps: Arc::new(self.gaps),
        }
    }
}

/// A query waiting for the connection counts of `key` (a board and the
/// revision it was asked at), and the request it answers.
#[derive(Debug)]
pub(crate) struct WaitingCounts {
    pub(crate) key: RatsnestKey,
    pub(crate) query: CountingQuery,
    pub(crate) waiting: WaitingCommand,
}

/// What a job worked out, with the board it was of (the next refill base).
#[derive(Clone)]
pub struct BoardWorked {
    pub(crate) fills: Arc<ZoneFills>,
    pub(crate) lines: Vec<RatLine>,
    pub(crate) counts: ConnectionCounts,
    pub(crate) board: Arc<PcbBoard>,
    /// The edge gaps `fills` keep (#4299).
    pub(crate) gaps: Arc<EdgeGaps>,
}

/// Sizes only: the frame probe names every message by its `Debug`, and a
/// large board's copper would cost more to print than to apply.
impl std::fmt::Debug for BoardWorked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoardWorked")
            .field("fills", &self.fills.iter().count())
            .field("lines", &self.lines.len())
            .field("unrouted", &self.counts.unrouted)
            .finish_non_exhaustive()
    }
}

/// One result is equal only to itself: messages compare results by
/// identity, never by the board they hold.
impl PartialEq for BoardWorked {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// What landing a job did.
#[derive(Debug, PartialEq)]
pub(crate) enum Landed {
    /// Its board revision is in view: its fills, lines and counts are held.
    Installed,
    /// Another revision or board is in view: only its counts were kept.
    Dropped,
    /// The job failed (a panic in the worker); the last fills stay.
    Failed(String),
}

/// The jobs of [`PcbRatsnest`].
/// They start empty and run as jobs (`inline` false), in the app and in
/// every test; a test reads fills after landing them (#3984).
#[derive(Debug, Default)]
pub(crate) struct BoardJobs {
    /// Per board, the revision whose job is in flight and that job: one
    /// per board.
    in_flight: BTreeMap<PathBuf, Slot>,
    /// Jobs a Repour made unusable while they ran: their results are
    /// dropped when they land.
    voided: BTreeSet<u64>,
    /// The last job started.
    last_job: u64,
    /// The board revision whose job failed: not started again until a
    /// Repour forgets it.
    failed: Option<RatsnestKey>,
    /// Per board, a Repour's report waiting for that board's job: the
    /// pours it names.
    owed_report: BTreeMap<PathBuf, Option<BTreeSet<Uuid>>>,
    /// Boards a Repour owes a whole fill: their next fill takes no refill
    /// base, whichever board's copper is held.
    whole: BTreeSet<PathBuf>,
    /// The queries waiting for a board revision's connection counts,
    /// answered when a job of that board lands or its tab closes.
    waiting: Vec<WaitingCounts>,
    /// Run the work inline in the canvas sync, as before #3971: a headless
    /// run ([`PcbRatsnest::run_inline`]).
    inline: bool,
    /// Jobs started so far.
    #[cfg(test)]
    started: u64,
}

impl BoardJobs {
    /// Repour of the board at `path`: its failed job may run again, and
    /// its job in flight started from the copper a Repour throws away, so
    /// its result is dropped. That job stays in flight until it lands, and
    /// only then the board's full fill starts: one running job per board.
    /// Other boards' jobs are untouched.
    pub(super) fn void(&mut self, path: &Path) {
        if (self.failed.as_ref()).is_some_and(|(at, _)| at.as_path() == path) {
            self.failed = None;
        }
        self.whole.insert(path.to_path_buf());
        self.reclaim(path);
        if let Some(slot) = self.in_flight.get(path) {
            self.voided.insert(slot.job);
        }
    }

    /// Forget that the job of `key` failed, so it may start again: the
    /// edge gaps of that revision changed (#4389).
    pub(super) fn forget_failure(&mut self, key: &RatsnestKey) {
        if self.failed.as_ref() == Some(key) {
            self.failed = None;
        }
    }

    /// Free the slot of the board at `path` if its job's task was dropped
    /// without landing it: that job never lands, so nothing waits for it.
    fn reclaim(&mut self, path: &Path) {
        if (self.in_flight.get(path)).is_some_and(Slot::dropped)
            && let Some(slot) = self.in_flight.remove(path)
        {
            self.voided.remove(&slot.job);
            // The whole fill that job owed is owed by its restart.
            if slot.whole {
                self.whole.insert(path.to_path_buf());
            }
        }
    }
}

impl PcbRatsnest {
    /// Whether the work runs inline in the canvas sync instead of a job.
    pub(crate) fn runs_inline(&self) -> bool {
        self.jobs.inline
    }

    /// Run the work as jobs, as the app does (the default, #3984): for a
    /// test of the job after [`Self::run_inline`].
    #[cfg(test)]
    pub(crate) fn run_jobs(&mut self) {
        self.jobs.inline = false;
    }

    /// Run the work inline in the canvas sync: a headless run has no window
    /// to keep answering, and its answer to an edit holds the edit's fills.
    pub(crate) fn run_inline(&mut self) {
        self.jobs.inline = true;
    }

    /// The job for `key` (the board `board` at that revision), unless its
    /// fills are held, a job for that board is in flight or its job failed.
    /// A job whose task was dropped unlanded no longer counts as in flight.
    pub(crate) fn start_job(&mut self, key: &RatsnestKey, board: &PcbBoard) -> Option<BoardJob> {
        self.jobs.reclaim(&key.0);
        let waits = self.key.as_ref() == Some(key)
            || self.jobs.in_flight.contains_key(&key.0)
            || self.jobs.failed.as_ref() == Some(key);
        if waits {
            return None;
        }
        self.jobs.last_job += 1;
        let id = self.jobs.last_job;
        let whole = self.jobs.whole.remove(&key.0);
        let base = if whole { None } else { self.refill_base() };
        (self.jobs.in_flight).insert(key.0.clone(), Slot::new(key.1, id, whole));
        #[cfg(test)]
        {
            self.jobs.started += 1;
        }
        Some(BoardJob {
            id,
            ..BoardJob::new(board.clone(), base)
        })
    }

    /// The refill base for the next fill of the board at `path`: none when
    /// a Repour owes it a whole fill (that debt now paid), else the last
    /// installed fills.
    pub(super) fn refill_base_for(&mut self, path: &Path) -> Option<RefillBase> {
        if self.jobs.whole.remove(path) {
            return None;
        }
        self.refill_base()
    }

    /// Land job `job`, started for `key`, `active` being the board
    /// revision in view. A job a Repour voided is dropped whole.
    pub(crate) fn land_job(
        &mut self,
        active: Option<&RatsnestKey>,
        key: RatsnestKey,
        job: u64,
        result: Result<Arc<BoardWorked>, String>,
    ) -> Landed {
        let (path, revision) = &key;
        if (self.jobs.in_flight.get(path)).is_some_and(|s| s.revision == *revision && s.job == job)
        {
            self.jobs.in_flight.remove(path);
        }
        if self.jobs.voided.remove(&job) {
            return Landed::Dropped;
        }
        let worked = match result {
            Ok(worked) => Arc::unwrap_or_clone(worked),
            Err(reason) => {
                // Only the revision in view stops its board's jobs; a stale
                // failure must not replace the one recorded for it.
                if active == Some(&key) {
                    self.jobs.failed = Some(key);
                }
                return Landed::Failed(reason);
            }
        };
        if active == Some(&key) {
            self.install(Some(key), worked);
            return Landed::Installed;
        }
        // The counts of a board out of view are its status bar's.
        self.keep_counts(key, worked.gaps, worked.counts);
        Landed::Dropped
    }

    /// Keep `counts` as those of `key`'s board at that revision, its fills
    /// kept `gaps`, unless a later revision's are kept already.
    pub(crate) fn keep_counts(
        &mut self,
        key: RatsnestKey,
        gaps: Arc<EdgeGaps>,
        counts: ConnectionCounts,
    ) {
        let (path, revision) = key;
        let newer = (self.counts.get(&path)).is_some_and(|(at, ..)| *at > revision);
        if !newer {
            self.counts.insert(path, (revision, gaps, counts));
        }
    }

    /// Hold `waiting` until the connection counts of `key` are known, a job
    /// of that board fails or its tab closes.
    pub(crate) fn wait_for_counts(
        &mut self,
        key: RatsnestKey,
        query: CountingQuery,
        waiting: WaitingCommand,
    ) {
        self.jobs.waiting.push(WaitingCounts {
            key,
            query,
            waiting,
        });
    }

    /// The queries waiting on the board at `path`, now taken.
    pub(crate) fn take_waiting_counts(&mut self, path: &Path) -> Vec<WaitingCounts> {
        let (mine, others) = std::mem::take(&mut self.jobs.waiting)
            .into_iter()
            .partition(|w| w.key.0 == path);
        self.jobs.waiting = others;
        mine
    }

    /// How many queries wait for counts.
    #[cfg(test)]
    pub(crate) fn waiting_counts(&self) -> usize {
        self.jobs.waiting.len()
    }

    /// Whether the fills of `key` are owed: not held, and a job for them
    /// runs or starts at the end of this update. False when they run inline
    /// or their job failed.
    pub(crate) fn is_pending(&self, key: &RatsnestKey) -> bool {
        !self.jobs.inline
            && self.key.as_ref() != Some(key)
            && self.jobs.failed.as_ref() != Some(key)
    }

    /// Whether the job of `key` failed: its fills are unavailable until a
    /// Repour, and nothing fills them in `update` meanwhile.
    pub(crate) fn job_failed(&self, key: &RatsnestKey) -> bool {
        self.jobs.failed.as_ref() == Some(key)
    }

    /// Whether a job for `key` (that board at that revision) runs.
    pub(crate) fn job_runs_for(&self, key: &RatsnestKey) -> bool {
        (self.jobs.in_flight.get(&key.0)).is_some_and(|s| s.revision == key.1 && !s.dropped())
    }

    /// The ticket the task running the job in flight for the board at
    /// `path` holds until the job lands; `None` when no job is in flight.
    pub(crate) fn job_ticket(&mut self, path: &Path) -> Option<JobTicket> {
        self.jobs.in_flight.get_mut(path).map(Slot::ticket)
    }

    /// What a job started now on `board`, its pours keeping `gaps`, works
    /// out, run on this thread: for tests that land a job through `update`
    /// without a runtime.
    #[cfg(test)]
    pub(crate) fn work_here(&self, board: &PcbBoard, gaps: EdgeGaps) -> BoardWorked {
        (BoardJob::new(board.clone(), self.refill_base()).keeping_edges(gaps)).run()
    }

    /// Every job in flight: its board, revision and id.
    #[cfg(test)]
    pub(crate) fn jobs_in_flight(&self) -> Vec<(PathBuf, u64, u64)> {
        (self.jobs.in_flight.iter())
            .map(|(path, slot)| (path.clone(), slot.revision, slot.job))
            .collect()
    }

    /// The job in flight for the board at `path`: its revision and id.
    #[cfg(test)]
    pub(crate) fn job_of(&self, path: &Path) -> Option<(u64, u64)> {
        (self.jobs.in_flight.get(path)).map(|slot| (slot.revision, slot.job))
    }

    /// Whether a job for the board at `path` is in flight.
    #[cfg(test)]
    pub(crate) fn job_in_flight(&self, path: &Path) -> bool {
        self.jobs.in_flight.contains_key(path)
    }

    /// How many jobs were started so far.
    #[cfg(test)]
    pub(crate) fn jobs_started(&self) -> u64 {
        self.jobs.started
    }

    /// Hold a Repour's report of the board at `path` (the pours `only`
    /// names) until that board's job lands.
    pub(crate) fn owe_report(&mut self, path: &Path, only: Option<BTreeSet<Uuid>>) {
        self.jobs.owed_report.insert(path.to_path_buf(), only);
    }

    /// The report owed for the board at `path`, now taken.
    pub(crate) fn take_owed_report(&mut self, path: &Path) -> Option<Option<BTreeSet<Uuid>>> {
        self.jobs.owed_report.remove(path)
    }

    /// Forget the report owed for the board at `path`, if any: its tab
    /// closed.
    pub(crate) fn drop_owed_report(&mut self, path: &Path) {
        self.take_owed_report(path);
    }

    /// Whether a report is owed for the board at `path`.
    #[cfg(test)]
    pub(crate) fn owes_report(&self, path: &Path) -> bool {
        self.jobs.owed_report.contains_key(path)
    }
}

#[cfg(test)]
#[path = "pcb_board_job_tests.rs"]
pub(crate) mod tests;
