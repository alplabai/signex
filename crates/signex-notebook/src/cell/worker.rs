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
    /// `notebook/`, `notebook/cell-output/`, `.signex/` or `.signex/cells/`
    /// is a link or not a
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
    /// The worker was started with every readable mapping executable
    /// (`READ_IMPLIES_EXEC`, `setarch -X`): seccomp could not keep W^X.
    #[error(
        "the worker was started with readable memory executable (READ_IMPLIES_EXEC), so the cell did not run"
    )]
    ReadImpliesExec,
    /// `/proc` shows only a container's tasks while the kernel counts every
    /// task of the person's uid (a PID namespace without its own user
    /// namespace): the worker's thread limit could not be set right.
    #[error(
        "the worker runs in a container whose /proc does not show all of the person's tasks, so its thread limit cannot be set; the cell did not run"
    )]
    HiddenTasks,
    /// The cell's answer went past one of its output limits.
    #[error("{}", output_sentence(*.what, *.limit))]
    OutputLimit { what: OutputLimitKind, limit: u64 },
    /// The kernel stopped the worker for memory.
    #[error("the cell went past its memory limit of {mib} MiB")]
    MemoryCap { mib: u64 },
    #[error("the Python worker speaks protocol {found}, this Signex {expected}")]
    OtherProtocol { found: u32, expected: u32 },
    /// The reply names a reason only the app makes, so the cell wrote the
    /// reply itself.
    #[error("the reply did not come from the Python worker; the cell wrote it itself")]
    ForgedReply,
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
    /// one that could not be moved was left where it is. A Signex document
    /// changed in place or gone cannot be undone here and is named. All in
    /// one answer, so no part hides another (review 4, minor 1).
    #[error("{}", planted_sentence(.removed, .moved, .kept, .changed, .gone))]
    Planted {
        removed: Vec<String>,
        moved: Vec<MovedFile>,
        kept: Vec<String>,
        #[serde(default)]
        changed: Vec<String>,
        #[serde(default)]
        gone: Vec<String>,
    },
    /// The run wrote more than its folders may grow by.
    #[error(
        "the cell wrote more than {mib} MiB under notebook/cell-output/ and .signex/cells/ and was stopped"
    )]
    OverQuota { mib: u64 },
    /// The cell folders hold more entries than one look counts; nothing
    /// runs until `folder` is cleared (review 4, minor 7).
    #[error(
        "{folder} holds too many files (more than {limit} in the cell folders) for cells to run"
    )]
    TooManyEntries { folder: String, limit: u64 },
    /// A file in a folder a cell writes in has another name (a hard link a
    /// received project brought): a write to it would land on its other
    /// name, the notebook perhaps, past every folder rule (review of the
    /// 2026-11-28 rulings, M1).
    #[error(
        "{path} has another name elsewhere (a hard link), so a cell could write through it; cells do not run while it is there"
    )]
    HardLinkedFile { path: String },
    /// The files under `notebook/` a cell may import could not all be
    /// read for the run's question, or one is of a kind no cell imports
    /// from a project: no cell runs (review of the 2026-11-28 rulings, M2
    /// and M3).
    #[error("{}", helper_sentence(*.issue, .path))]
    HelperFiles { path: String, issue: HelperIssue },
    /// The cell wrote compiled or packed Python under `notebook/` (in
    /// `notebook/cell-output/`), which no run imports past: the run fails,
    /// and no later one runs until the file is gone.
    #[error(
        "the cell wrote {path}, compiled or packed Python, which may not be under notebook/; delete it or move it out of notebook/, or no cell runs"
    )]
    PackedFileWritten { path: String },
    /// The helper files under `notebook/` changed after the run's question
    /// was answered (an earlier cell wrote one, or a pull did): this cell
    /// does not run, and the next run asks again.
    #[error(
        "the Python files under notebook/ changed since the cells were allowed; run again to be asked"
    )]
    HelpersChanged,
    /// A folder or file under the cell folders could not be listed or read
    /// while the cell ran (a folder made without its owner's rights): what
    /// is in it cannot be counted or checked, so the cell was stopped
    /// (review of PR #3276, major 1).
    #[error(
        "{path} could not be listed, so what the cell wrote there could not be checked; the cell was stopped"
    )]
    FolderNotListed { path: String },
}

/// Why the helper files under `notebook/` stop a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelperIssue {
    /// More entries under `notebook/` than are read for the question.
    TooMany,
    /// A helper file, or all of them together, past the size read.
    TooLarge,
    /// A folder or file could not be read.
    Unreadable,
    /// `notebook/` is a file, not a folder.
    NotAFolder,
    /// `notebook/` is a link, or a link there leads out of the project
    /// (or nowhere) where a cell could import through it.
    Link,
    /// Compiled or packed Python (`__pycache__`, `.pyc`, `.zip`, `.whl`,
    /// `.egg`), which would import over the source the person can read.
    Bytecode,
}

fn helper_sentence(issue: HelperIssue, path: &str) -> String {
    let why = match issue {
        HelperIssue::TooMany => "holds too many files to check before cells run",
        HelperIssue::TooLarge => "holds Python files too large to check before cells run",
        HelperIssue::Unreadable => "could not be read to check it before cells run",
        HelperIssue::Link => "is a link that leads out of the project or nowhere",
        HelperIssue::NotAFolder => "is a file where the notebook folder belongs",
        HelperIssue::Bytecode => {
            "is compiled or packed Python, which may not be under notebook/ (move it out of notebook/, or delete it if a cell made it)"
        }
    };
    format!("{path} {why}; cells do not run")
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

    /// Whether the worker itself may report this. A cell can write a reply
    /// of its own (`os.write(1, ...)` then `os._exit(0)`), so the app takes
    /// from the worker only what the worker makes; the rest (the sweep's
    /// findings, the limits) the app makes itself (review 4, minor 2).
    pub fn worker_may_send(&self) -> bool {
        matches!(
            self,
            WorkerProblem::InsideWorker { .. }
                | WorkerProblem::Privileged
                | WorkerProblem::ThreadsLeft { .. }
                | WorkerProblem::WeakLandlock
                | WorkerProblem::ReadImpliesExec
                | WorkerProblem::HiddenTasks
                | WorkerProblem::HardLinkedFile { .. }
                | WorkerProblem::LinkedFolder { .. }
        )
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

/// A file the sweep moved out of the way: where it was and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedFile {
    pub from: String,
    pub to: String,
}

fn planted_sentence(
    removed: &[String],
    moved: &[MovedFile],
    kept: &[String],
    changed: &[String],
    gone: &[String],
) -> String {
    let mut parts = Vec::new();
    if !changed.is_empty() {
        parts.push(format!(
            "the cell changed a Signex document: {}",
            changed.join(", ")
        ));
    }
    if !gone.is_empty() {
        parts.push(format!(
            "a Signex document is gone after the cell ran: {}",
            gone.join(", ")
        ));
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 4, minor 2: a reply a cell forged names no sweep finding or
    /// limit of its own making; only the worker's own reasons pass.
    #[test]
    fn the_worker_may_send_only_its_own_reasons() {
        let own = [
            WorkerProblem::InsideWorker { why: "x".into() },
            WorkerProblem::Privileged,
            WorkerProblem::ThreadsLeft { count: 2 },
            WorkerProblem::WeakLandlock,
            WorkerProblem::ReadImpliesExec,
            WorkerProblem::HiddenTasks,
            WorkerProblem::HardLinkedFile { path: "n".into() },
            WorkerProblem::LinkedFolder { path: "n".into() },
        ];
        assert!(own.iter().all(WorkerProblem::worker_may_send));
        let not_its = [
            WorkerProblem::Planted {
                removed: vec![],
                moved: vec![MovedFile {
                    from: "a".into(),
                    to: "/etc/passwd".into(),
                }],
                kept: vec![],
                changed: vec![],
                gone: vec![],
            },
            WorkerProblem::OverQuota { mib: 1 },
            WorkerProblem::MemoryCap { mib: 1 },
            WorkerProblem::OutputLimit {
                what: OutputLimitKind::Text,
                limit: 1,
            },
            WorkerProblem::NoConfinement,
            WorkerProblem::TooManyEntries {
                folder: "n".into(),
                limit: 1,
            },
            WorkerProblem::HelperFiles {
                path: "notebook/__pycache__".into(),
                issue: HelperIssue::Bytecode,
            },
            WorkerProblem::PackedFileWritten {
                path: "notebook/cell-output/r.zip".into(),
            },
            WorkerProblem::HelpersChanged,
            WorkerProblem::FolderNotListed {
                path: "notebook/cell-output/h".into(),
            },
        ];
        assert!(!not_its.iter().any(WorkerProblem::worker_may_send));
    }
}
