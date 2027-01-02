//! What the copies of documents never saved are filed under (#4512), and the
//! move of a copy to another key of the same document. `AutosaveState` holds
//! both; `autosave/filing.rs` keeps them.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::app::core::project_id::ProjectId;
use crate::app::core::recovery_names::CopyKey;

/// What the copy of a document is filed under. By default its path alone.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub(crate) struct Filed {
    key: CopyKey,
    /// The open project it was made in: two projects can share the id in
    /// their files, so the key does not tell them apart.
    project: Option<ProjectId>,
}

impl Filed {
    pub(crate) fn new(key: CopyKey, project: Option<ProjectId>) -> Self {
        Self { key, project }
    }

    pub(crate) fn key(self) -> CopyKey {
        self.key
    }

    /// The project that New made the document in.
    pub(crate) fn project(self) -> Option<ProjectId> {
        self.project
    }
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
    pub(crate) fn new(path: PathBuf, from: CopyKey, to: CopyKey) -> Self {
        Self {
            path,
            from,
            to,
            discard: Arc::default(),
        }
    }

    /// The copy is being removed: what this move brings goes too.
    pub(crate) fn discard(&self) {
        self.discard.store(true, Ordering::SeqCst);
    }

    pub(crate) fn is_discarded(&self) -> bool {
        self.discard.load(Ordering::SeqCst)
    }

    /// Whether `other` is this very move.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.discard, &other.discard)
    }
}
