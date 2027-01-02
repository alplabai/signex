//! What the bookkeeping of store saves holds, as plain data; what is done
//! with it is in [`super::port`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;
use signex_io::ContentHash;

/// Whether two paths name one file on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameFile {
    Same,
    Different,
    /// The answer could not be read. Treated as a match when deciding to
    /// skip an older snapshot (nothing wrong can reach disk), but never as
    /// grounds to overwrite another file's ledger record.
    Unknown,
}

/// How two paths that are spelled differently relate on disk.
pub trait AskSameFile: Send + Sync {
    /// Whether `a` and `b` name one file on disk. The ledger asks only when
    /// two different spellings share a key: aliases of one file must be
    /// ordered, distinct files must both land.
    fn same_file(&self, a: &Path, b: &Path) -> SameFile;
}

/// One save asked: the spelling it was asked under and who asked.
pub type AskedSave = (PathBuf, Subject);

/// What a store found at a file: its content, `None` when nothing was there.
pub type SeenVersion = Option<ContentHash>;

/// Stands for one waiting file write, whose bytes its caller keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileWriteTicket(pub(super) u64);

/// The store saves still to end, per file.
#[derive(Default)]
pub(super) struct PortSaves {
    /// Store writes not yet answered, per spelling: `true` once overdue.
    pub(super) writing: HashMap<PathBuf, bool>,
    /// The save queued behind each of them, per spelling. It holds a
    /// in-flight token and a `saving` registration from its queueing, and the
    /// caller's mark of when it was queued.
    pub(super) queued: HashMap<PathBuf, (AskedSave, u64)>,
    /// Files whose last store write was lost, per spelling: the hash of
    /// the bytes it carried. The next save reads the file first.
    pub(super) lost: HashMap<PathBuf, ContentHash>,
    /// Saves asked while their project's bind runs.
    pub(super) after_bind: Vec<(AskedSave, Option<PathBuf>)>,
    /// What the last refused save of each file found there, per spelling:
    /// what the card's Overwrite may replace (write-ledger.md, B4).
    pub(super) seen: HashMap<PathBuf, SeenVersion>,
    /// The file writes that wait for another write or a bind, in the order
    /// they were asked, and the number of the last ticket given.
    pub(super) file_writes: Vec<FileWriteTicket>,
    pub(super) last_file_write: u64,
}

/// How a store write that ended leaves the save queued behind it.
#[derive(Debug, PartialEq, Eq)]
pub enum QueuedAfter {
    /// Nothing was queued.
    None,
    /// The write answered: the queued save runs now, checked again. It still
    /// holds its token and registration, so a rename or quit waiting on the
    /// barrier never sees the gap; the caller hands them over with
    /// `DocumentSaves::queued_handed_over` once the save began or was refused.
    /// With the mark it was queued with.
    Runs(AskedSave, u64),
    /// The write was lost or overdue: the queued save is refused.
    Refused(AskedSave),
}
