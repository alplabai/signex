//! The plain data the journal queues and their gate hold (#2253, IO grant
//! series S4, S5a): a queued line, its lane, the gate's counts, each project
//! instance's lines, the cutoffs and what the quit collected. No waits and
//! no clock: those stay in `gate.rs` and `queue.rs`, which keep the methods.
//! UI-free (`scripts/uifree-state.txt`).

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use signex_commands::admission::Subject;
use signex_io::AppendCutoff;

use super::append::Journal;
use crate::app::ProjectId;
use crate::app::core::ports::effect::{InstalledPorts, Issued};

/// One line waiting to be appended: the append admission stamped for it,
/// the ports it is performed through, and the line as it was before its
/// stamp, for admission to stamp again under a rebind.
pub(crate) struct Queued {
    pub(crate) journal: Journal,
    pub(super) issued: Issued,
    pub(super) ports: Arc<InstalledPorts>,
    // The line as it was before its stamp, in its parts.
    pub(super) folder: PathBuf,
    pub(super) line: String,
    pub(super) max_lines: u32,
    pub(super) subject: Subject,
    /// Its id on the gate once counted (`Gate::count_pushed`), 0 before.
    pub(super) id: u64,
}

/// Which queue a drain belongs to: the edit and access lines, or the
/// admission lines, which wait on a queue of their own (ADR-0008 D7). A
/// queue holds one lane's lines, so its batch says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Records,
    Admission,
}

/// What runs on the gate: every drain task, close flush and hold, and of
/// them the holds for a bind, changed together under one lock so the quit
/// never sees a write hidden behind a hold or a hold taken for a write.
#[derive(Default)]
pub(super) struct Count {
    pub(super) all: usize,
    pub(super) holds: usize,
}

/// Where a line not started goes once the quit took the lines (#4229): the
/// lines it took and each queued after, into the quit's own flush, until
/// that flush has ended; then nowhere, and it is said as not written. A
/// close takes its project's lines from here, so each has one owner.
#[derive(Default)]
pub(super) enum AfterQuit {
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

pub(super) struct Lines {
    pub(super) folder: PathBuf,
    pub(super) pushed: u64,
    pub(super) written: u64,
    /// The id given to the last line counted.
    pub(super) last_line: u64,
    /// The ids of its lines counted and not ended: what a mark waits on,
    /// line by line, so a line queued later cannot stand in for one of
    /// them (#4230).
    pub(super) open: BTreeSet<u64>,
}

/// The cutoff of each project instance's appends, and the one the quit set
/// for every instance, a later one included.
#[derive(Default)]
pub(super) struct Cutoffs {
    pub(super) by_project: HashMap<ProjectId, AppendCutoff>,
    pub(super) all: Option<Instant>,
    /// What drain tasks that ended once the quit began handed to it to say.
    pub(super) handed: Vec<String>,
}
