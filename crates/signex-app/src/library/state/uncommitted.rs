//! Libraries with saved changes no git commit holds yet (#858).
//!
//! The library store keeps the truth; a job that read or wrote a library asks
//! for it last (`LibraryAccess::commit_state`) and leaves it in the library's
//! handle. This is the copy `view` reads, refreshed after every update (see
//! `sync_view_caches_in`), and the "Commit now" retry runs off the update
//! thread like every other git write.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_library::{CommitOutcome, LibraryAdapter, UncommittedChanges};

use super::LibraryState;
use crate::library::access::LibraryHandle;

/// Per-library "saved, not committed" state, keyed by the `.snxlib` path.
#[derive(Debug, Default)]
pub struct UncommittedState {
    pending: HashMap<PathBuf, UncommittedChanges>,
    /// Libraries with a "Commit now" running, so a second press is ignored.
    committing: HashSet<PathBuf>,
}

/// What a finished "Commit now" says, for the Messages panel.
#[derive(Debug, PartialEq, Eq)]
pub enum CommitNowReport {
    Committed,
    NothingToCommit,
    StillNotCommitted(String),
    Failed(String),
}

impl LibraryState {
    /// The saved-but-uncommitted changes of the library at `root`.
    pub fn uncommitted_in(&self, root: &Path) -> Option<&UncommittedChanges> {
        self.uncommitted.pending.get(root)
    }

    /// A "Commit now" of the library at `root` is running.
    pub fn is_committing(&self, root: &Path) -> bool {
        self.uncommitted.committing.contains(root)
    }

    /// The library roots with a "Commit now" running.
    pub fn committing_roots(&self) -> impl Iterator<Item = &Path> {
        self.uncommitted.committing.iter().map(PathBuf::as_path)
    }

    /// Copy every open library's uncommitted state from its handle, where
    /// the last read or write of the library left it. Asks nothing.
    pub fn sync_uncommitted(&mut self) {
        let mut pending = HashMap::new();
        for lib in &self.open_libraries {
            let changes = (self.mounts.get(lib.library_id)).and_then(LibraryHandle::uncommitted);
            if let Some(changes) = changes {
                pending.insert(lib.root.clone(), changes.clone());
            }
        }
        if pending != self.uncommitted.pending {
            self.uncommitted.pending = pending;
        }
        let open: HashSet<&PathBuf> = self.open_libraries.iter().map(|l| &l.root).collect();
        self.uncommitted
            .committing
            .retain(|root| open.contains(root));
    }

    /// Start a "Commit now": the adapter to run it on, or `None` when the
    /// library has nothing pending, is unmounted or is already committing.
    pub fn begin_commit_pending(&mut self, root: &Path) -> Option<Arc<dyn LibraryAdapter>> {
        if self.uncommitted.committing.contains(root)
            || !self.uncommitted.pending.contains_key(root)
        {
            return None;
        }
        let library_id = self.library_at(root)?.library_id;
        let adapter = self.set.get_shared(library_id)?;
        self.uncommitted.committing.insert(root.to_path_buf());
        Some(adapter)
    }

    /// A "Commit now" finished: refresh the state and say what happened.
    pub fn finish_commit_pending(
        &mut self,
        root: &Path,
        result: Result<CommitOutcome, String>,
    ) -> CommitNowReport {
        self.uncommitted.committing.remove(root);
        self.sync_uncommitted();
        match result {
            Ok(CommitOutcome::Committed) => CommitNowReport::Committed,
            Ok(CommitOutcome::NothingToCommit) => CommitNowReport::NothingToCommit,
            Ok(CommitOutcome::NotCommitted { reason }) => {
                CommitNowReport::StillNotCommitted(reason)
            }
            Err(error) => CommitNowReport::Failed(error),
        }
    }
}
