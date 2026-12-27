//! The port that reads one of a project's agent journals (ADR-0006, port
//! table: `JournalReader`; IO grant series S5a). Read only, and kept apart
//! from [`crate::JournalSink`] so an append grant never reads and a read
//! grant never appends. A request names a project root and one journal,
//! never a path. Completion-style, like every driven port.

use crate::{EffectScope, Failure, JournalKind, Reply, StoreKey};

/// The most bytes a journal read returns; a larger journal is refused. The
/// adapter keeps a journal to a few MiB, so this is only reached by a file
/// that is not a journal.
pub const JOURNAL_MAX_READ_BYTES: u64 = 512 * 1024 * 1024;

/// A read of `kind`'s journal of the project rooted at `project`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalRead {
    pub project: StoreKey,
    pub kind: JournalKind,
}

/// `Ok(None)`: the project folder was reached and has no such journal. Any
/// journal that cannot be read is an `Err`, never an empty journal.
pub type JournalReadOutcome = Result<Option<Vec<u8>>, Failure>;

/// Reading the agent's journals.
pub trait JournalReader: Send + Sync {
    /// Read `read`'s journal, within `scope`'s read confine. Nothing is
    /// written, created or locked.
    fn read(&self, scope: &EffectScope, read: JournalRead, reply: Reply<JournalReadOutcome>);
}
