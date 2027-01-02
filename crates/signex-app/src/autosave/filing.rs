//! What the copies of documents never saved are filed under (#4512), and the
//! move of a copy to another key of the same document.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use signex_types::document_id::DocumentId;

use super::AutosaveState;
use crate::app::ProjectId;
use crate::app::core::recovery_names::CopyKey;

/// What the copy of a document never saved is filed under.
#[derive(Debug, Clone, Copy, Serialize)]
pub(super) struct Filed {
    key: CopyKey,
    /// The open project it was made in: two projects can share the id in
    /// their files, so the key does not tell them apart.
    project: Option<ProjectId>,
}

/// A copy being moved from one key of its document to another.
#[derive(Debug, Clone, Serialize)]
pub struct Refile {
    pub path: PathBuf,
    pub(crate) from: CopyKey,
    pub(crate) to: CopyKey,
    /// The copy was removed meanwhile (a save, a discard): the task removes
    /// what it moved.
    #[serde(skip)]
    discard: Arc<AtomicBool>,
}

impl Refile {
    pub(crate) fn is_discarded(&self) -> bool {
        self.discard.load(Ordering::SeqCst)
    }

    fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.discard, &other.discard)
    }
}

/// Completion of one [`Refile`].
#[derive(Debug, Clone, Serialize)]
pub struct AutosaveRefiled {
    pub refile: Refile,
    /// Whether the move brought a copy to the new key.
    pub result: Result<bool, String>,
}

impl AutosaveState {
    /// What the copy of `path` is filed under.
    pub(crate) fn copy_key(&self, path: &Path) -> CopyKey {
        self.filed
            .get(path)
            .map_or(CopyKey::Path, |filed| filed.key)
    }

    /// The project that New made the document at `path` in.
    pub(crate) fn copy_project(&self, path: &Path) -> Option<ProjectId> {
        self.filed.get(path).and_then(|filed| filed.project)
    }

    /// From now on the copy of `path` is written, read and removed under
    /// `key`.
    pub(crate) fn file_copy_under(&mut self, path: &Path, key: CopyKey) {
        if key == CopyKey::Path {
            self.filed.remove(path);
            return;
        }
        let project = self.copy_project(path);
        let filed = Filed { key, project };
        self.filed.insert(path.to_path_buf(), filed);
    }

    /// [`Self::file_copy_under`] for a document New made in `project`.
    pub(crate) fn file_new_copy_under(
        &mut self,
        path: &Path,
        key: CopyKey,
        project: Option<ProjectId>,
    ) {
        let filed = Filed { key, project };
        self.filed.insert(path.to_path_buf(), filed);
    }

    /// The document at `old` lives at `new` now, never saved as before.
    pub(super) fn file_renamed(&mut self, old: &Path, new: &Path) {
        match self.filed.get(old).copied() {
            Some(filed) => self.filed.insert(new.to_path_buf(), filed),
            None => self.filed.remove(new),
        };
    }

    /// The file of `project` holds the id `new` in place of `old`: the next
    /// run looks for the copies of its never-saved documents under `new`.
    /// Their moves are due ([`Self::take_changed_keys`]).
    pub(crate) fn project_id_changed(
        &mut self,
        project: ProjectId,
        old: DocumentId,
        new: DocumentId,
    ) {
        let [from, to] = [old, new].map(|id| CopyKey::NeverSaved { project: Some(id) });
        // The copy under the old path of a renamed document stays where its
        // owed move looks for it; that move files it under the new key.
        let paths: Vec<PathBuf> = (self.filed.iter())
            .filter(|(_, filed)| filed.project == Some(project) && filed.key == from)
            .filter(|(path, _)| !self.is_moving_out(path))
            .map(|(path, _)| path.clone())
            .collect();
        for path in paths {
            self.file_copy_under(&path, to);
            self.refiles_due.push((path, from));
        }
    }

    /// The copies whose key changed since the last call, each with the key
    /// it is still filed under.
    pub(crate) fn take_changed_keys(&mut self) -> Vec<(PathBuf, CopyKey)> {
        std::mem::take(&mut self.refiles_due)
    }

    /// The copy of `path` starts to move from `from` to `to`. `None` while
    /// another move still brings it to `from`: the end of that one sends it
    /// on ([`Self::finish_refile`]).
    pub(crate) fn begin_refile(
        &mut self,
        path: &Path,
        from: CopyKey,
        to: CopyKey,
    ) -> Option<Refile> {
        if (self.refiling.iter()).any(|running| running.path == path && running.to == from) {
            return None;
        }
        let refile = Refile {
            path: path.to_path_buf(),
            from,
            to,
            discard: Arc::default(),
        };
        self.refiling.push(refile.clone());
        Some(refile)
    }

    /// The move `done` ended.
    pub(crate) fn finish_refile(&mut self, done: &Refile) {
        if let Some(i) = (self.refiling.iter()).position(|running| running.is_same(done)) {
            self.refiling.remove(i);
        }
    }

    /// The copy of `path` is being removed: one on its way to another key
    /// goes too. It is the same copy, since nothing writes for `path` while
    /// it moves.
    pub(super) fn discard_refiles(&mut self, path: &Path) {
        for running in (self.refiling.iter()).filter(|running| running.path == path) {
            running.discard.store(true, Ordering::SeqCst);
        }
    }
}
