//! `NativePersonalStore`: the `PersonalStore` port in the person's own data
//! folder (#4205). The record of a project's notebook results is
//! `cell-results/<hash of the project's real path>.json`, the folder, name
//! and bytes the app always used, so a record kept before still counts. The
//! data folder is held as a root of a [`ScopedFs`] of the store's own
//! (write-ledger.md, B7), made here and handed to no one: the ports that
//! work in projects share another one, so no scope of theirs, whatever its
//! confine names, reaches the data folder by this hold. No link is followed
//! at a name.
//!
//! shortcut: the version is compared right before the write, not under a
//! lock, as `NativeDocumentStore` does; add a lock file when a kind cannot
//! afford that another process writes in between.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use signex_io::{
    ContentHash, EffectScope, Expect, Failure, PersonalItem, PersonalKind, PersonalReadOutcome,
    PersonalRecord, PersonalStore, PersonalWrite, Reply, StoreKey, WriteOutcome,
};
use signex_io_platform_fs::{ConfineError, Landing, Links, OwnName, Root};

use crate::journal_sink::{journal_failure, not_a_folder};
use crate::scoped_fs::{ScopedFs, failure_of, real_path_of};
use crate::token_of;

/// The native personal store: the records under the person's data folder.
#[derive(Debug, Clone)]
pub struct NativePersonalStore {
    /// Holds the data folder and nothing else. Never handed out.
    fs: Arc<ScopedFs>,
    /// `None`: this computer names no data folder.
    data: Option<StoreKey>,
}

impl NativePersonalStore {
    /// The store in the data folder `data`, opened here when it is there and
    /// at the first call that finds it otherwise; `None` holds no record and
    /// refuses every write.
    pub fn new(data: Option<PathBuf>) -> Self {
        // Only an empty path or one with a NUL has no key: it names no folder.
        let data =
            data.and_then(|path| StoreKey::root(path.into_os_string().into_encoded_bytes()).ok());
        let fs = ScopedFs::default();
        if let Some(Err(refused)) = data.as_ref().map(|data| fs.own_root(data)) {
            tracing::debug!("{refused}; the next read or write tries again");
        }
        Self {
            fs: Arc::new(fs),
            data,
        }
    }

    /// The held data folder `data`; `MissingParentDir` when it is not there.
    fn root(&self, data: &StoreKey) -> Result<Arc<Root>, Failure> {
        self.fs
            .own_root(data)
            .map_err(|refused| match refused.failure {
                Failure::NotFound => Failure::MissingParentDir,
                other => other,
            })
    }

    fn read_now(&self, scope: &EffectScope, at: &PersonalItem) -> PersonalReadOutcome {
        at.readable_in(scope)?;
        let name = file_name(at)?;
        let Some(data) = &self.data else {
            return Ok(None);
        };
        let read = self
            .root(data)
            .and_then(|root| read_record(&root, at.kind, &name));
        match read {
            // No data folder: nothing is kept here.
            Err(Failure::MissingParentDir) => Ok(None),
            read => read,
        }
    }

    fn write_now(&self, scope: &EffectScope, write: &PersonalWrite) -> WriteOutcome {
        self.try_write(scope, write)
            .unwrap_or_else(WriteOutcome::Failed)
    }

    fn try_write(
        &self,
        scope: &EffectScope,
        write: &PersonalWrite,
    ) -> Result<WriteOutcome, Failure> {
        write.allowed_in(scope)?;
        let (kind, name) = (write.at.kind, file_name(&write.at)?);
        let data = (self.data.as_ref())
            .ok_or_else(|| Failure::Io("no data folder to record the results in".to_string()))?;
        // The data folder itself is never made here.
        let root = self.root(data)?;
        let observed = read_record(&root, kind, &name)?.map(|record| record.version);
        if !write.expect.admits(observed.as_ref()) {
            return Ok(WriteOutcome::ExpectationFailed { observed });
        }
        match land(&root, &name, write) {
            Ok(()) => Ok(WriteOutcome::Written {
                version: token_of(&write.bytes),
            }),
            // Made since the check above: kept, and told as it is.
            Err(ConfineError::AlreadyExists) => {
                let observed = read_record(&root, kind, &name)?.map(|record| record.version);
                Ok(WriteOutcome::ExpectationFailed { observed })
            }
            Err(cause) => Err(journal_failure(cause)),
        }
    }
}

/// Put the bytes of `write` at `name` in their kind's folder, made when it
/// is missing. A new record lands without replacing one. What failed after
/// the bytes landed, or in the cleanup of a refused write, is logged.
fn land(root: &Root, name: &str, write: &PersonalWrite) -> Result<(), ConfineError> {
    let folder = root.path().join(folder_name(write.at.kind));
    root.create_folders(&folder)?;
    let landing = match write.expect {
        Expect::Absent => Landing::New,
        Expect::Version(_) | Expect::VersionOrAbsent(_) => Landing::ReplaceWhereModesAreFixed,
    };
    let path = folder.join(name);
    match root.write(&path, &write.bytes, landing, Links::Refuse) {
        Ok(written) => {
            for note in &written.notes {
                tracing::warn!(record = %path.display(), "after the record was written: {note}");
            }
            for warning in &written.warnings {
                tracing::warn!(record = %path.display(), "{warning}");
            }
            Ok(())
        }
        Err(unwritten) => {
            for note in &unwritten.notes {
                tracing::warn!(record = %path.display(), "cleanup after a refused write: {note}");
            }
            Err(unwritten.cause)
        }
    }
}

/// The record `name` of `kind` in the data folder `root`.
fn read_record(root: &Root, kind: PersonalKind, name: &str) -> PersonalReadOutcome {
    let folder = folder_name(kind);
    match root.read_own_in(OsStr::new(folder), OsStr::new(name), kind.max_bytes()) {
        Ok(bytes) => Ok(bytes.map(|bytes| PersonalRecord {
            version: token_of(&bytes),
            bytes,
        })),
        Err((OwnName::Folder, ConfineError::NotAFile)) => {
            Err(not_a_folder(&root.path().join(folder)))
        }
        Err((OwnName::Folder, error)) => Err(failure_of(error)),
        Err((OwnName::File, error)) => Err(journal_failure(error)),
    }
}

/// The folder of a kind's records, in the data folder.
fn folder_name(kind: PersonalKind) -> &'static str {
    match kind {
        PersonalKind::NotebookResults => "cell-results",
    }
}

/// The file name of the record `at`. A project's is the hash of its real
/// path, links followed, so every way to its folder finds one record and a
/// copied or moved project starts with none.
fn file_name(at: &PersonalItem) -> Result<String, Failure> {
    match at.kind {
        PersonalKind::NotebookResults => {
            let real = real_path_of(&at.item).ok_or(Failure::UnsupportedKey)?;
            Ok(hashed_name(&real.to_string_lossy()))
        }
    }
}

/// The SHA-256 of `text` in lower-case hex, as a JSON file's name.
pub(crate) fn hashed_name(text: &str) -> String {
    let digest = ContentHash::of(text.as_bytes()).to_raw();
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{hex}.json")
}

impl PersonalStore for NativePersonalStore {
    fn read(&self, scope: &EffectScope, at: PersonalItem, reply: Reply<PersonalReadOutcome>) {
        reply.send(self.read_now(scope, &at));
    }

    fn write(&self, scope: &EffectScope, write: PersonalWrite, reply: Reply<WriteOutcome>) {
        reply.send(self.write_now(scope, &write));
    }
}
