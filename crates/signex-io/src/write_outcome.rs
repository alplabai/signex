//! What one document write completed with (ADR-0006 names it `WriteOutcome`).
//! The variants are *this record's reading* (write-ledger.md, Stage C), not a
//! maintainer decision; the failure names are ADR-0006's ("What lands when").

use crate::VersionToken;

/// The answer to one document write.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteOutcome {
    /// The bytes landed; `version` is the stored document's new version.
    Written { version: VersionToken },
    /// The write's `Expect` did not hold, so nothing was written. `observed`
    /// is the version found, `None` when nothing was there.
    ExpectationFailed { observed: Option<VersionToken> },
    /// The store could not do the write.
    Failed(Failure),
}

/// Why a store could not do a write.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Failure {
    /// The document, or the folder it belongs in, is not there.
    NotFound,
    /// The platform has not granted access to the key.
    PermissionNeeded,
    /// The key leaves the effect's confine.
    RefusedReference,
    /// The deadline passed before the store could do the write.
    TimedOut,
    /// Any other store failure, as the store words it.
    Io(String),
}
