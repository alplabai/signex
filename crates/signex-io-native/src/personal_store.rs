//! `NativePersonalStore`: the `PersonalStore` port in the person's own data
//! folder (#4205). The record of a project's notebook results is
//! `cell-results/<hash of the project's real path>.json`, the folder, name
//! and bytes the app always used, so a record kept before still counts. The
//! data folder is no confine root of a project, so it is opened here at each
//! call and never bound in `ScopedFs`; its files are reached only through
//! `signex-io-platform-fs`, which follows no link at a name.
//!
//! shortcut: the version is compared right before the write, not under a
//! lock, as `NativeDocumentStore` does; add a lock file when a kind cannot
//! afford that another process writes in between.

use std::ffi::OsStr;
use std::path::PathBuf;

use signex_io::{
    ContentHash, EffectScope, Expect, Failure, PersonalItem, PersonalKind, PersonalReadOutcome,
    PersonalRecord, PersonalStore, PersonalWrite, Reply, WriteOutcome,
};
use signex_io_platform_fs::{ConfineError, Landing, Links, OwnName, Root};

use crate::journal_sink::{journal_failure, not_a_folder};
use crate::scoped_fs::{failure_of, path_of};
use crate::token_of;

/// The native personal store: the records under the person's data folder.
#[derive(Debug, Clone)]
pub struct NativePersonalStore {
    /// `None`: this computer names no data folder.
    data: Option<PathBuf>,
}

impl NativePersonalStore {
    /// The store in the data folder `data`; `None` holds no record and
    /// refuses every write.
    pub fn new(data: Option<PathBuf>) -> Self {
        Self { data }
    }

    fn read_now(&self, scope: &EffectScope, at: &PersonalItem) -> PersonalReadOutcome {
        at.readable_in(scope)?;
        let name = file_name(at)?;
        let Some(data) = &self.data else {
            return Ok(None);
        };
        match Root::open(data) {
            Ok(root) => read_record(&root, at.kind, &name),
            // Nothing was ever kept here.
            Err(ConfineError::NotFound) => Ok(None),
            Err(error) => Err(failure_of(error)),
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
        let root = Root::open(data).map_err(|error| match error {
            ConfineError::NotFound => Failure::MissingParentDir,
            other => failure_of(other),
        })?;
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
            let path = path_of(&at.item).ok_or(Failure::UnsupportedKey)?;
            let real = std::fs::canonicalize(&path).unwrap_or(path);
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
