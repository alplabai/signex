//! The port for storing design documents (ADR-0006, port table:
//! `DocumentStore`). Completion-style: each read and write answers through
//! its `Reply`. The whole-document write of write-ledger.md Stage C and the
//! whole-document read are here; the other shapes land with their slices.

use std::time::Instant;

use crate::{EffectScope, Expect, Failure, Reply, StoreKey, WriteOutcome};

/// What one whole-document read completed with: the document's bytes, or
/// why the store could not read them (`Failure::NotFound` when nothing is
/// there).
pub type ReadOutcome = Result<Vec<u8>, Failure>;

/// What making a document's folder completed with. A folder that is already
/// there is `Ok`.
pub type FolderOutcome = Result<(), Failure>;

/// One whole-document write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentWrite {
    pub key: StoreKey,
    pub bytes: Vec<u8>,
    pub expect: Expect,
    /// The core computed it from the time it was given (ADR-0006, S3). A
    /// store that can stop its work answers `Failure::TimedOut` after it.
    /// An `Instant` on this machine's monotonic clock; a remote boundary
    /// carries the remaining budget as a `Duration` (write-ledger.md, B4).
    pub deadline: Instant,
}

/// What a store supports, so the core issues no effect it cannot serve
/// (ADR-0006, "Compatibility"). Fields are added by the slices that need them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StoreCapabilities {
    /// The store hands out version tokens, so it serves `Expect::Version`.
    pub version_tokens: bool,
}

impl StoreCapabilities {
    /// These capabilities with `version_tokens` set to `yes`.
    pub fn with_version_tokens(self, yes: bool) -> Self {
        Self {
            version_tokens: yes,
            ..self
        }
    }
}

/// Storing and reading design documents.
pub trait DocumentStore: Send + Sync {
    fn capabilities(&self) -> StoreCapabilities;

    /// Write `write.bytes` at `write.key` when `write.expect` holds, within
    /// `scope`.
    fn write(&self, scope: &EffectScope, write: DocumentWrite, reply: Reply<WriteOutcome>);

    /// Read the whole document at `key`, within `scope`'s read confine.
    fn read(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ReadOutcome>);

    /// Make the one folder at `folder`, within `scope`, for a document's
    /// first save (`notebook/` in a project). The folder above it must be
    /// there: a store never makes a missing project folder again and
    /// answers `Failure::MissingParentDir`. A store that has no folders to
    /// make keeps this answer.
    fn make_folder(&self, _scope: &EffectScope, _folder: StoreKey, reply: Reply<FolderOutcome>) {
        reply.send(Err(Failure::Io("this store makes no folders".into())));
    }
}

#[cfg(test)]
mod tests {
    use super::StoreCapabilities;

    #[test]
    fn capabilities_start_empty_and_take_version_tokens() {
        assert!(!StoreCapabilities::default().version_tokens);
        let caps = StoreCapabilities::default().with_version_tokens(true);
        assert!(caps.version_tokens);
    }
}
