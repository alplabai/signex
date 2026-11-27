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
    /// The run changed a Signex document in its folders; it cannot be
    /// undone here, so the cell fails and names it.
    #[error("the cell changed a Signex document: {}", .paths.join(", "))]
    DocumentChanged { paths: Vec<String> },
    /// The run wrote more than its folders may grow by.
    #[error(
        "the cell wrote more than {mib} MiB under notebook/ and .signex/cells/ and was stopped"
    )]
    OverQuota { mib: u64 },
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
