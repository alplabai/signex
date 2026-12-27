//! The native [`JournalReader`]: one journal of a project bound in
//! [`ScopedFs`], read through the held root with
//! [`Root::read_own_in`](signex_io_platform_fs::Root::read_own_in). Nothing
//! is made and no lock is taken, since opening the lock file would create
//! it; a read during a rotation is made again inside the root's read.

use std::ffi::OsStr;
use std::sync::Arc;

use signex_io::{
    EffectScope, Failure, JOURNAL_FOLDER, JOURNAL_MAX_READ_BYTES, JournalRead, JournalReadOutcome,
    JournalReader, Reply,
};
use signex_io_platform_fs::{ConfineError, OwnName};

use crate::ScopedFs;
use crate::journal_sink::{journal_failure, not_a_folder};
use crate::scoped_fs::failure_of;

/// The native journal reader: the journals under the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeJournalReader {
    fs: Arc<ScopedFs>,
}

impl NativeJournalReader {
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self { fs }
    }

    fn read_now(&self, scope: &EffectScope, read: &JournalRead) -> JournalReadOutcome {
        let scoped = self.fs.for_read(scope, &read.project)?;
        // The deepest granted root holding the key could be a parent
        // project: only a root bound as this very project is read.
        if scoped.root_key() != &read.project {
            return Err(Failure::RefusedReference);
        }
        let folder = scoped.path().join(JOURNAL_FOLDER);
        let name = OsStr::new(read.kind.file_name());
        match (scoped.root()).read_own_in(OsStr::new(JOURNAL_FOLDER), name, JOURNAL_MAX_READ_BYTES)
        {
            Ok(bytes) => Ok(bytes),
            Err((OwnName::Folder, ConfineError::Link)) => Err(Failure::RefusedReference),
            Err((OwnName::Folder, ConfineError::NotAFile)) => Err(not_a_folder(&folder)),
            Err((OwnName::Folder, error)) => Err(failure_of(error)),
            Err((OwnName::File, error)) => Err(journal_failure(error)),
        }
    }
}

impl JournalReader for NativeJournalReader {
    fn read(&self, scope: &EffectScope, read: JournalRead, reply: Reply<JournalReadOutcome>) {
        reply.send(self.read_now(scope, &read));
    }
}
