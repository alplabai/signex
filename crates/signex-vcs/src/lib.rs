//! `signex-vcs`: the version-control contracts (ADR-0006, port table). Today
//! only [`VersionHistory`], the read of one document at one revision, whose
//! first user is the History restore (write-ledger.md, B8). Implementations
//! live in `signex-io-*` crates.

use std::time::Instant;

use signex_io::{EffectScope, Failure, Reply, StoreKey};

/// A read of `document` as `revision` held it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRead {
    pub document: StoreKey,
    /// The revision's id as its history names it (a commit id for git).
    pub revision: String,
    /// As `signex_io::DocumentWrite::deadline`: the read answers
    /// `Failure::TimedOut` once it passed.
    pub deadline: Instant,
}

/// Why a version could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum VersionFailure {
    /// The project keeps no version history that can be opened, and why.
    NoHistory(String),
    /// The history holds no such revision, and why.
    UnknownRevision(String),
    /// The revision does not hold the document as a file.
    NotInRevision,
    /// The document cannot be reached, or the read failed.
    Store(Failure),
}

impl From<Failure> for VersionFailure {
    fn from(failure: Failure) -> Self {
        Self::Store(failure)
    }
}

/// The document's bytes at the revision, or why they could not be read.
pub type VersionReadOutcome = Result<Vec<u8>, VersionFailure>;

/// Reading design history. Recording it is another port (ADR-0006:
/// `VersionRecorder`), so installing this one never grants a commit.
pub trait VersionHistory: Send + Sync {
    /// Read `read.document` at `read.revision` from the history of the bound
    /// root the document lies under, within `scope`'s read confine. Nothing
    /// is written or created.
    fn read(&self, scope: &EffectScope, read: VersionRead, reply: Reply<VersionReadOutcome>);
}
