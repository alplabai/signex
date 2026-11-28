//! Why a cell's worker process gave no answer of its own: the runner's
//! reasons, kept as data so the app names each one from its catalog
//! (`notebook_cells.ftl`, "What a worker says") and the page prints the
//! English sentence ([`WorkerProblem`]'s `Display`) as it prints every
//! other note.

use serde::{Deserialize, Serialize};

/// Why a worker failed, before, around or after the cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "problem", rename_all = "snake_case")]
pub enum WorkerProblem {
    /// The OS cannot confine a worker on this platform (#3215).
    #[error("OS confinement for cells is not available on this platform yet")]
    NoConfinement,
    /// `notebook/`, `.signex/` or `.signex/cells/` is a link or not a
    /// folder.
    #[error("{path} is a link or not a folder; cells do not run through it")]
    LinkedFolder { path: String },
    #[error("the cells' folder could not be made: {why}")]
    ScratchFolder { why: String },
    #[error("the Python worker did not start: {why}")]
    DidNotStart { why: String },
    #[error("the Python worker could not be confined: {why}")]
    NotConfined { why: String },
    #[error("the cell could not be handed to the worker: {why}")]
    HandOff { why: String },
    #[error("the Python worker could not be watched: {why}")]
    NotWatched { why: String },
    /// The worker itself did not run the cell: it could not start Python,
    /// or its own confinement did not hold (root, a second thread, a weak
    /// Landlock, a cell folder leading out).
    #[error("the Python worker did not run the cell: {why}")]
    InsideWorker { why: String },
    /// The worker runs as root or holds a capability: its limits would not
    /// hold it.
    #[error("cells do not run as root or with raised privileges")]
    Privileged,
    /// A thread of the start-up was still there when the sandbox was to
    /// close (`count` 0: not known).
    #[error("the worker had {count} threads when it closed the sandbox, where it must have one")]
    ThreadsLeft { count: u64 },
    /// The kernel's Landlock does not hold the cell's files in full.
    #[error(
        "this kernel's Landlock does not hold the cell's files in full (it needs Landlock ABI 3, Linux 6.2 or later)"
    )]
    WeakLandlock,
    /// The cell's answer went past one of its output limits.
    #[error("{}", output_sentence(*.what, *.limit))]
    OutputLimit { what: OutputLimitKind, limit: u64 },
    /// The kernel stopped the worker for memory.
    #[error("the cell went past its memory limit of {mib} MiB")]
    MemoryCap { mib: u64 },
    #[error("the Python worker speaks protocol {found}, this Signex {expected}")]
    OtherProtocol { found: u32, expected: u32 },
    /// It ended with no answer, and no limit explains why.
    #[error("the Python worker stopped ({status}) {last}")]
    Ended { status: String, last: String },
    /// It died of a signal no limit sends (a crash).
    #[error("the Python worker crashed (signal {signal})")]
    Crashed { signal: i32 },
    /// The run left what a cell must never make in its folders. A link, a
    /// FIFO, a device or a socket (never the person's data) was removed; a
    /// Signex document was moved, never deleted, into the run's quarantine
    /// folder, since the person may have made it there while the cell ran;
    /// one that could not be moved was left where it is.
    #[error("{}", planted_sentence(.removed, .moved, .kept))]
    Planted {
        removed: Vec<String>,
        moved: Vec<MovedFile>,
        kept: Vec<String>,
    },
    /// The run changed or removed a Signex document in its folders; that
    /// cannot be undone here, so the cell fails and names each.
    #[error("{}", touched_sentence(.changed, .removed))]
    DocumentChanged {
        changed: Vec<String>,
        removed: Vec<String>,
    },
    /// The run wrote more than its folders may grow by.
    #[error(
        "the cell wrote more than {mib} MiB under notebook/ and .signex/cells/ and was stopped"
    )]
    OverQuota { mib: u64 },
}

/// Which output limit a cell's answer went past.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputLimitKind {
    /// Printed text, in bytes.
    Text,
    /// One figure's SVG, in bytes.
    FigureSize,
    /// The number of figures.
    FigureCount,
}

impl WorkerProblem {
    /// The error kind the page names it with, as Python would.
    pub fn page_kind(&self) -> &'static str {
        match self {
            WorkerProblem::OutputLimit { .. } => "OutputLimitError",
            WorkerProblem::MemoryCap { .. } => "MemoryError",
            _ => "WorkerError",
        }
    }
}

fn output_sentence(what: OutputLimitKind, limit: u64) -> String {
    match what {
        OutputLimitKind::Text => {
            format!("the cell printed more than {limit} bytes; the rest was cut")
        }
        OutputLimitKind::FigureSize => {
            format!("a figure was larger than {limit} bytes and was left out")
        }
        OutputLimitKind::FigureCount => {
            format!("the cell drew more than {limit} figures; the rest were left out")
        }
    }
}

fn touched_sentence(changed: &[String], removed: &[String]) -> String {
    let mut parts = Vec::new();
    if !changed.is_empty() {
        parts.push(format!(
            "the cell changed a Signex document: {}",
            changed.join(", ")
        ));
    }
    if !removed.is_empty() {
        parts.push(format!(
            "a Signex document is gone after the cell ran: {}",
            removed.join(", ")
        ));
    }
    parts.join("; ")
}

/// A file the sweep moved out of the way: where it was and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedFile {
    pub from: String,
    pub to: String,
}

fn planted_sentence(removed: &[String], moved: &[MovedFile], kept: &[String]) -> String {
    let mut parts = Vec::new();
    if !removed.is_empty() {
        parts.push(format!(
            "the cell made a link, FIFO or device, removed: {}",
            removed.join(", ")
        ));
    }
    if !moved.is_empty() {
        let each: Vec<String> = moved
            .iter()
            .map(|file| format!("{} to {}", file.from, file.to))
            .collect();
        parts.push(format!(
            "a Signex document appeared while the cell ran and was moved, not deleted: {}",
            each.join(", ")
        ));
    }
    if !kept.is_empty() {
        parts.push(format!(
            "a Signex document appeared while the cell ran and could not be moved: {}",
            kept.join(", ")
        ));
    }
    parts.join("; ")
}
