//! The three journals a line is appended to (#2253). The append itself (the
//! shared lock, the cut-line repair, one write, the rotation) is the
//! `JournalSink` adapter's (IO grant series S4); the app reaches it only
//! through a stamped `Effect::AppendJournal`. See `docs/AGENT_JOURNALS.md`,
//! "Append".

/// One of a project's journals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Journal {
    /// `agent-edits.jsonl`: the document-changing agent commands.
    Edits,
    /// `agent-access.jsonl`: connections and their capabilities.
    Access,
    /// `agent-admission.jsonl`: admission's decisions (ADR-0008 D7).
    Admission,
}

impl Journal {
    /// The journal's file name, as the port names it.
    pub const fn file_name(self) -> &'static str {
        self.kind().file_name()
    }

    /// The journal the `JournalSink` port names for this one.
    pub(crate) const fn kind(self) -> signex_io::JournalKind {
        match self {
            Self::Edits => signex_io::JournalKind::Edits,
            Self::Access => signex_io::JournalKind::Access,
            Self::Admission => signex_io::JournalKind::Admission,
        }
    }
}
