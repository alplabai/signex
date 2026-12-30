//! `NativeDocumentStore`: the `DocumentStore` port on the local file system,
//! through the shared [`ScopedFs`] (write-ledger.md, B7). The native store
//! has no version token of its own, so a document's token is its content
//! hash (B4): a write reads the file, compares its hash with the write's
//! `Expect`, and lands by temp file and rename. A local file system cannot
//! stop a write once begun, so the deadline is the runner's (`Overdue`). A
//! read reaches the file through the scope's read confine on the held root.

use std::sync::Arc;

use signex_io::{
    ChangeOutcome, ContentHash, DocumentStore, DocumentWrite, EffectScope, Expect, Failure,
    ListOutcome, Listed, ListedKind, Made, OperationOutcome, ReadOutcome, RemoveEntry, Reply,
    RetargetEntry, StoreCapabilities, StoreKey, VersionToken, WriteOutcome,
};
use signex_io_platform_fs::{ConfineError, Landing, Links, PlaceKind};

use crate::scoped_fs::failure_of;
use crate::{Bin, ScopedFs};

/// The largest document a read returns, or a write compares against before
/// it replaces it.
pub(crate) const MAX_DOCUMENT_BYTES: u64 = 1 << 30;

/// The native document store: documents under the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeDocumentStore {
    pub(crate) fs: Arc<ScopedFs>,
    /// Where a delete puts files; `None` refuses one.
    pub(crate) bin: Option<Arc<dyn Bin>>,
}

impl NativeDocumentStore {
    /// A store without a bin.
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self { fs, bin: None }
    }

    /// This store, its deletes going to `bin`.
    #[must_use]
    pub fn with_bin(self, bin: Arc<dyn Bin>) -> Self {
        Self {
            bin: Some(bin),
            ..self
        }
    }

    fn read_now(&self, scope: &EffectScope, key: &StoreKey) -> ReadOutcome {
        let scoped = self.fs.for_read(scope, key)?;
        scoped
            .root()
            .read(scoped.path(), MAX_DOCUMENT_BYTES)
            .map_err(failure_of)
    }

    fn list_now(&self, scope: &EffectScope, folder: &StoreKey) -> ListOutcome {
        let scoped = self.fs.for_read(scope, folder)?;
        let entries = scoped.root().list(scoped.path()).map_err(failure_of)?;
        let listed = entries.into_iter().map(|(name, kind)| Listed {
            name: name.to_string_lossy().into_owned(),
            kind: match kind {
                PlaceKind::File => ListedKind::File,
                PlaceKind::Folder => ListedKind::Folder,
                PlaceKind::Nothing | PlaceKind::Other => ListedKind::Other,
            },
        });
        Ok(listed.collect())
    }

    fn make_folder_now(&self, scope: &EffectScope, folder: &StoreKey) -> ChangeOutcome {
        let scoped = self.fs.for_write(scope, folder)?;
        let (root, path) = (scoped.root(), scoped.path());
        // A link to a folder inside the root is a folder already there.
        if root.probe(path).map_err(failure_of)?.kind == PlaceKind::Folder {
            return Ok(false);
        }
        root.make_folder(path).map_err(failure_of)
    }

    fn take_back_now(&self, scope: &EffectScope, made: &Made) -> ChangeOutcome {
        let scoped = self.fs.for_write(scope, made.key())?;
        let (root, path) = (scoped.root(), scoped.path());
        let taken = match made {
            Made::Document { version, .. } => {
                root.remove_file_if(path, MAX_DOCUMENT_BYTES, |bytes| {
                    token_of(bytes) == *version
                })
            }
            Made::Folder(_) => root.remove_empty_folder(path),
            _ => return Err(Failure::Io("an unknown kind of creation".to_string())),
        };
        taken.map_err(failure_of)
    }

    /// Write `bytes` at `key` when `expect` holds; whether everything after
    /// the bytes landed worked too.
    pub(crate) fn write_noting(
        &self,
        scope: &EffectScope,
        key: &StoreKey,
        bytes: &[u8],
        expect: &Expect,
    ) -> (WriteOutcome, bool) {
        let scoped = match self.fs.for_write(scope, key) {
            Ok(scoped) => scoped,
            Err(failure) => return (WriteOutcome::Failed(failure), true),
        };
        let observed = match scoped.root().read(scoped.path(), MAX_DOCUMENT_BYTES) {
            Ok(bytes) => Some(token_of(&bytes)),
            Err(ConfineError::NotFound) => None,
            Err(error) => return (WriteOutcome::Failed(failure_of(error)), true),
        };
        if !expect.admits(observed.as_ref()) {
            return (WriteOutcome::ExpectationFailed { observed }, true);
        }
        // `Absent` lands without replacing, so a file put at the name after
        // the check above is kept and answers as a failed expectation.
        let landing = match expect {
            Expect::Absent => Landing::New,
            Expect::Version(_) | Expect::VersionOrAbsent(_) => Landing::Replace,
        };
        match scoped
            .root()
            .write(scoped.path(), bytes, landing, Links::FollowInside)
        {
            Ok(written) => {
                // The write stands; what failed after the bytes landed is
                // reported, not hidden (`Written`).
                for note in &written.notes {
                    tracing::warn!(key = %key, "after the document was written: {note}");
                }
                for warning in &written.warnings {
                    tracing::warn!(key = %key, "{warning}");
                }
                let version = token_of(bytes);
                (WriteOutcome::Written { version }, written.notes.is_empty())
            }
            Err(unwritten) => {
                for note in &unwritten.notes {
                    tracing::warn!(key = %key, "cleanup after a refused write: {note}");
                }
                if matches!(unwritten.cause, ConfineError::AlreadyExists)
                    && let Ok(bytes) = scoped.root().read(scoped.path(), MAX_DOCUMENT_BYTES)
                {
                    let observed = Some(token_of(&bytes));
                    return (WriteOutcome::ExpectationFailed { observed }, true);
                }
                (WriteOutcome::Failed(failure_of(unwritten.cause)), true)
            }
        }
    }

    /// The document at `key`, read within the write confine.
    pub(crate) fn read_to_write(&self, scope: &EffectScope, key: &StoreKey) -> ReadOutcome {
        let scoped = self.fs.for_write(scope, key)?;
        scoped
            .root()
            .read(scoped.path(), MAX_DOCUMENT_BYTES)
            .map_err(failure_of)
    }
}

/// The version token of a document's bytes: their content hash (B4).
pub fn token_of(bytes: &[u8]) -> VersionToken {
    VersionToken::new(ContentHash::of(bytes).to_raw())
}

impl DocumentStore for NativeDocumentStore {
    fn capabilities(&self) -> StoreCapabilities {
        StoreCapabilities::default()
            .with_version_tokens(true)
            .with_bin(self.bin.is_some())
    }

    fn write(&self, scope: &EffectScope, write: DocumentWrite, reply: Reply<WriteOutcome>) {
        let (outcome, _) = self.write_noting(scope, &write.key, &write.bytes, &write.expect);
        reply.send(outcome);
    }

    fn read(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ReadOutcome>) {
        reply.send(self.read_now(scope, &key));
    }

    fn list(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ListOutcome>) {
        reply.send(self.list_now(scope, &folder));
    }

    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ChangeOutcome>) {
        reply.send(self.make_folder_now(scope, &folder));
    }

    fn take_back(&self, scope: &EffectScope, made: Made, reply: Reply<ChangeOutcome>) {
        reply.send(self.take_back_now(scope, &made));
    }

    fn retarget_entry(
        &self,
        scope: &EffectScope,
        plan: RetargetEntry,
        reply: Reply<OperationOutcome>,
    ) {
        reply.send(self.retarget_now(scope, &plan));
    }

    fn remove_entry(&self, scope: &EffectScope, plan: RemoveEntry, reply: Reply<OperationOutcome>) {
        reply.send(self.remove_now(scope, &plan));
    }
}
