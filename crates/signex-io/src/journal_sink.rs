//! The port for the agent's journals (ADR-0006, port table: `JournalSink`;
//! IO grant series S4). Append only: a request names a project root and one
//! of the three journals, never a path, so the port can write nothing but
//! those three files. The lock every journal of a project shares, the repair
//! of a cut last line and the rotation at the line cap are the adapter's;
//! the caller gets no rename, delete or other write through it.
//! Completion-style, like every driven port.

use crate::{EffectScope, Failure, Reply, StoreKey};

/// The folder of a project's agent files, under the project root.
pub const JOURNAL_FOLDER: &str = ".signex";

/// The lock every journal of a project shares. A sibling, never the journal
/// itself: rotation renames the journal, which would orphan a lock on the
/// old file.
pub const JOURNAL_LOCK_FILE: &str = "agent-journal.lock";

/// No journal line is shorter than this, newline included, so a journal of
/// `n` bytes holds at most `n / JOURNAL_MIN_LINE_BYTES` lines: an adapter
/// counts lines for rotation only above that.
pub const JOURNAL_MIN_LINE_BYTES: usize = 64;

/// One of a project's journals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalKind {
    /// `agent-edits.jsonl`: the document-changing agent commands.
    Edits,
    /// `agent-access.jsonl`: connections and their capabilities.
    Access,
    /// `agent-admission.jsonl`: admission's decisions (ADR-0008 D7).
    Admission,
}

impl JournalKind {
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Edits => "agent-edits.jsonl",
            Self::Access => "agent-access.jsonl",
            Self::Admission => "agent-admission.jsonl",
        }
    }
}

/// The most bytes one journal line takes, its newline included. A longer
/// line, or one holding a line break, is refused by the sink.
pub const JOURNAL_MAX_LINE_BYTES: usize = 64 * 1024;

/// One line for one journal of the project at `project`: appended whole,
/// on a new line, and the journal kept to at most `max_lines` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalAppend {
    pub project: StoreKey,
    pub kind: JournalKind,
    /// The line, without its newline.
    pub line: String,
    pub max_lines: u32,
}

/// A line appended, or why it is not known to be.
pub type JournalOutcome = Result<Appended, NotAppended>;

/// The line is in its journal. `rotation` is why the journal was then not
/// kept to its cap, when it was not: the line stays written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appended {
    pub rotation: Option<Failure>,
}

/// Why a line is not known to be in its journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotAppended {
    /// Refused before any byte of the line was written: the journal is as
    /// it was.
    Refused(Failure),
    /// The write of the line began and its end could not be confirmed: the
    /// line, or part of it, may be in the journal.
    Unconfirmed(Failure),
}

/// Appending to the agent's journals.
pub trait JournalSink: Send + Sync {
    /// Append `append.line` to its journal, within `scope`'s write confine.
    fn append(&self, scope: &EffectScope, append: JournalAppend, reply: Reply<JournalOutcome>);
}
