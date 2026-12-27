//! The port for storing design documents (ADR-0006, port table:
//! `DocumentStore`). Completion-style: each read and write answers through
//! its `Reply`. The whole-document write of write-ledger.md Stage C and the
//! whole-document read are here; the other shapes land with their slices.

use std::time::Instant;

use crate::{
    EffectScope, Expect, Failure, OperationOutcome, RemoveEntry, Reply, RetargetEntry, StoreKey,
    VersionToken, WriteOutcome,
};

/// What one whole-document read completed with: the document's bytes, or
/// why the store could not read them (`Failure::NotFound` when nothing is
/// there).
pub type ReadOutcome = Result<Vec<u8>, Failure>;

/// What one folder holds, or why the store could not list it
/// (`Failure::NotFound` when nothing is there).
pub type ListOutcome = Result<Vec<Listed>, Failure>;

/// One entry of a listed folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its name in the folder; one that is not Unicode reads as its nearest
    /// text, which names nothing to read.
    pub name: String,
    pub kind: ListedKind,
}

/// What a listed entry is itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListedKind {
    File,
    Folder,
    /// A link, whatever it leads to, or anything else.
    Other,
}

/// Whether a folder was made, or a creation taken back, or why the store
/// could not. `false`: the folder was there already, or what was to be taken
/// back is gone or no longer as it was made, so nothing changed.
pub type ChangeOutcome = Result<bool, Failure>;

/// Something a creation put in the store, as it was made: what a creation
/// that fails part way takes back.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Made {
    /// A document, at the version its write answered.
    Document {
        key: StoreKey,
        version: VersionToken,
    },
    /// A folder; it is taken back only while it is empty.
    Folder(StoreKey),
}

impl Made {
    /// The key of what was made.
    #[must_use]
    pub fn key(&self) -> &StoreKey {
        match self {
            Self::Document { key, .. } | Self::Folder(key) => key,
        }
    }
}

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
    /// The store has a bin, so it serves [`DocumentStore::remove_entry`]
    /// with something to remove. Without one a delete is refused.
    pub bin: bool,
}

impl StoreCapabilities {
    /// These capabilities with `version_tokens` set to `yes`.
    pub fn with_version_tokens(self, yes: bool) -> Self {
        Self {
            version_tokens: yes,
            ..self
        }
    }

    /// These capabilities with `bin` set to `yes`.
    pub fn with_bin(self, yes: bool) -> Self {
        Self { bin: yes, ..self }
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

    /// List what the folder `folder` holds, in no order and not what its own
    /// folders hold, within `scope`'s read confine. A store that lists
    /// nothing says so.
    fn list(&self, _scope: &EffectScope, _folder: StoreKey, reply: Reply<ListOutcome>) {
        reply.send(Err(no_such_change()));
    }

    /// Make the one folder `folder` for new documents, within `scope`. Its
    /// parent must be there (`Failure::MissingParentDir`), so the caller
    /// knows each folder it made. A store that makes no folder says so.
    fn make_folder(&self, _scope: &EffectScope, _folder: StoreKey, reply: Reply<ChangeOutcome>) {
        reply.send(Err(no_such_change()));
    }

    /// Take back what a creation made, within `scope`: a document only while
    /// it still is the version made, a folder only while it is empty. A
    /// store that takes nothing back says so.
    fn take_back(&self, _scope: &EffectScope, _made: Made, reply: Reply<ChangeOutcome>) {
        reply.send(Err(no_such_change()));
    }

    /// Apply `plan` as one operation, within `scope`: every expectation is
    /// checked before the move, and a failed entry undoes it.
    fn retarget_entry(
        &self,
        _scope: &EffectScope,
        _plan: RetargetEntry,
        reply: Reply<OperationOutcome>,
    ) {
        reply.send(OperationOutcome::unsupported());
    }

    /// Apply `plan` as one operation, within `scope`: every expectation is
    /// checked before the entry is written, and the bin comes last.
    fn remove_entry(
        &self,
        _scope: &EffectScope,
        _plan: RemoveEntry,
        reply: Reply<OperationOutcome>,
    ) {
        reply.send(OperationOutcome::unsupported());
    }
}

/// The failure of a store that lists or makes no folder and takes nothing back.
pub(crate) fn no_such_change() -> Failure {
    Failure::Io("the store does not support this".to_string())
}

#[cfg(test)]
mod tests {
    use super::StoreCapabilities;

    #[test]
    fn capabilities_start_empty_and_take_version_tokens() {
        assert!(!StoreCapabilities::default().version_tokens);
        let caps = StoreCapabilities::default().with_version_tokens(true);
        assert!(caps.version_tokens && !caps.bin);
        assert!(caps.with_bin(true).bin);
    }
}
