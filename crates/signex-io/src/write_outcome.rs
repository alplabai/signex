//! What one document write completed with (ADR-0006 names it `WriteOutcome`).
//! Its three shapes follow write-ledger.md, Stage C. The failures are
//! ADR-0006's ("What lands when") plus `MissingParentDir`, `UnsupportedKey`
//! and `ReadOnly`, one typed failure per cause, the platform's own cause kept
//! (decided 2026-12-16, Hakan; write-ledger.md, B4 and B7).

use crate::VersionToken;

/// The answer to one document write.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteOutcome {
    /// The bytes landed; `version` is the stored document's new version.
    Written { version: VersionToken },
    /// The write's `Expect` did not hold, so nothing was written. `observed`
    /// is the version found, `None` when nothing was there: a write whose
    /// `Expect` refuses a missing document (`Expect::Version`) answers this,
    /// never `Failure::NotFound`; `Expect::VersionOrAbsent` admits it and
    /// writes; a missing parent folder is `Failure::MissingParentDir`.
    ExpectationFailed { observed: Option<VersionToken> },
    /// The store could not do the write.
    Failed(Failure),
}

/// Why a store could not do a write. A variant with a `String` keeps the
/// cause as the store words it, so the user is told why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Failure {
    /// The document is not there, for an operation that carries no `Expect`
    /// on the key (a read). A write whose `Expect` refuses a missing document
    /// (`Expect::Version`) answers
    /// `WriteOutcome::ExpectationFailed { observed: None }`; a missing parent
    /// folder is `MissingParentDir`.
    NotFound,
    /// The folder the document belongs in is not there, or is no longer the
    /// folder the key names (a held folder handle whose folder was moved);
    /// nothing was written and no folder was made (write-ledger.md, B7;
    /// decided 2026-12-16, Hakan).
    MissingParentDir,
    /// The platform has not granted access to the key: a missing platform
    /// permission (decided 2026-12-16, Hakan).
    PermissionNeeded(String),
    /// The file or its file system is read-only, so the write was refused;
    /// not a missing permission (decided 2026-12-16, Hakan).
    ReadOnly(String),
    /// This platform cannot represent the key as a place (a name it cannot
    /// hold); neither a refused reference nor an `Io` failure (decided
    /// 2026-12-16, Hakan). Named `UnsupportedKey`, not `InvalidKey`: the key
    /// itself is valid, only this platform cannot hold it (write-ledger.md, B4).
    UnsupportedKey,
    /// The key leaves the effect's confine, through a link out of it or a
    /// dangling link included (decided 2026-12-16, Hakan).
    RefusedReference,
    /// A link sits at the key's name, where the operation follows none (an
    /// `ArtifactSink` write): nothing was written and the link's target is
    /// untouched.
    LinkAtName,
    /// The key lies under a root the scope's confine grants, and no bind
    /// holds that root now (an `ArtifactSink` effect; Hakan 2026-12-20). A
    /// key outside the confine, or under a granted root held only by a
    /// newer bind, stays `RefusedReference`, so a caller learns nothing of
    /// a root it is not granted. `NativeDocumentStore` answers
    /// `RefusedReference` for an unbound key, as before.
    NotBound,
    /// The volume keeps no stable identity for the picked file's folder, so
    /// the store cannot hold that folder for the write
    /// (`ArtifactSink::write_picked`); nothing was written.
    NoStableIdentity,
    /// The place the key is on has no bin (a network share on Windows), and
    /// a store never removes a document permanently instead.
    NoBin,
    /// The deadline passed before the store could do the write.
    TimedOut,
    /// Any other store failure.
    Io(String),
}
