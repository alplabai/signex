//! The native [`VersionRecorder`]: a commit in the git repository a root
//! bound in [`ScopedFs`] holds, made by the library crate's project adapter,
//! which starts the repository when there is none. The author is this
//! machine's git identity. What a person changes in a repository itself is
//! in `repository_change`, which needs no bound root.

use std::path::PathBuf;
use std::sync::Arc;

use signex_io::{EffectScope, Failure, Reply, StoreKey};
use signex_library::LibraryError;
use signex_library::adapters::local_git_project::LocalGitProjectAdapter;
use signex_vcs::change::{BranchSwitch, RepositoryChange, RepositoryChangeOutcome, SwitchOutcome};
use signex_vcs::{
    NotRecorded, RecordOutcome, Recorded, RecordedContent, VersionRecord, VersionRecorder,
};

use crate::version_history::root_and_below;
use crate::{ScopedFs, repository_change};

/// The native version recorder: the repositories at the roots of `fs`.
#[derive(Debug, Clone)]
pub struct NativeVersionRecorder {
    fs: Arc<ScopedFs>,
}

/// A document's bound root and its path below it.
struct Placed {
    root: PathBuf,
    below: PathBuf,
}

impl NativeVersionRecorder {
    pub fn new(fs: Arc<ScopedFs>) -> Self {
        Self { fs }
    }

    fn record_now(&self, scope: &EffectScope, record: &VersionRecord) -> RecordOutcome {
        let Placed { root, below } = self.placed(scope, &record.document)?;
        // Every key is checked before a repository is started.
        let moved_from = match &record.content {
            RecordedContent::MovedFrom(old) => Some(self.placed(scope, old)?),
            RecordedContent::Bytes(_) | RecordedContent::WorkingFile => None,
        };
        if moved_from.as_ref().is_some_and(|old| old.root != root) {
            return Err(Failure::RefusedReference.into());
        }

        let repository = LocalGitProjectAdapter::open_or_init(root).map_err(not_opened)?;
        let message = &record.message;
        let commit = match (moved_from, &record.content) {
            (Some(old), _) => repository.commit_rename(&old.below, &below, message),
            (None, RecordedContent::Bytes(bytes)) => {
                repository.commit_path_with_bytes(&below, bytes, message)
            }
            (None, _) => repository.commit_path(&below, message),
        };
        match commit {
            Ok(Some(id)) => Ok(Recorded::Version(id.to_string())),
            Ok(None) => Ok(Recorded::Unchanged),
            Err(error) => Err(NotRecorded::Failed(error.to_string())),
        }
    }

    /// Where `key` lies in `scope`'s write confine: below a held root, since
    /// the root itself is no document.
    fn placed(&self, scope: &EffectScope, key: &StoreKey) -> Result<Placed, Failure> {
        let scoped = self.fs.for_write_or_unbound(scope, key)?;
        let (root, below) = root_and_below(&scoped, key)?;
        if below.as_os_str().is_empty() {
            return Err(Failure::RefusedReference);
        }
        Ok(Placed {
            root: root.to_path_buf(),
            below: below.to_path_buf(),
        })
    }
}

fn not_opened(error: LibraryError) -> NotRecorded {
    match error {
        LibraryError::VersionControlRefused(reason) => NotRecorded::HistoryRefused(reason),
        error => NotRecorded::NoHistory(error.to_string()),
    }
}

impl VersionRecorder for NativeVersionRecorder {
    fn record(&self, scope: &EffectScope, record: VersionRecord, reply: Reply<RecordOutcome>) {
        reply.send(self.record_now(scope, &record));
    }

    fn change(
        &self,
        scope: &EffectScope,
        change: RepositoryChange,
        reply: Reply<RepositoryChangeOutcome>,
    ) {
        reply.send(repository_change::change(scope, &change));
    }

    fn switch(&self, scope: &EffectScope, switch: BranchSwitch, reply: Reply<SwitchOutcome>) {
        reply.send(repository_change::switch(scope, &switch));
    }
}
