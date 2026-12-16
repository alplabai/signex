//! What one document write completed with (ADR-0006 names it `WriteOutcome`).
//! Its three shapes follow write-ledger.md, Stage C. The failures are
//! ADR-0006's ("What lands when") plus `UnsupportedKey` and `ReadOnly`, one
//! typed failure per cause (decided 2026-12-16, Hakan; write-ledger.md, B4).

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
    /// The platform has not granted access to the key: a missing platform
    /// permission (decided 2026-12-16, Hakan).
    PermissionNeeded,
    /// The file or its file system is read-only, so the write was refused;
    /// not a missing permission (decided 2026-12-16, Hakan).
    ReadOnly,
    /// This platform cannot represent the key as a place (a name it cannot
    /// hold); neither a refused reference nor an `Io` failure (decided
    /// 2026-12-16, Hakan, who left `InvalidKey` or `UnsupportedKey` open).
    UnsupportedKey,
    /// The key leaves the effect's confine, a link out of it included
    /// (decided 2026-12-16, Hakan).
    RefusedReference,
    /// The deadline passed before the store could do the write.
    TimedOut,
    /// Any other store failure, as the store words it.
    Io(String),
}
