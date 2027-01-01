//! What a document says of itself, whatever its kind: the one answer the
//! document list and Save All read.

use std::path::Path;

use super::document_kinds;
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;

/// How a held document stands against its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentStatus {
    pub(crate) is_unsaved: bool,
    pub(crate) save: SaveStatus,
    /// Does it refuse edits or a save because of how its file was read?
    pub(crate) is_read_only: bool,
}

/// The saves of a document. Both can be true at once: a save can run while
/// the reason the one before it failed is still kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SaveStatus {
    pub(crate) is_running: bool,
    /// Why the last save failed, while none has landed since.
    pub(crate) last_failure: Option<String>,
}

impl SaveStatus {
    /// What the save records hold for `path`.
    pub(super) fn recorded(docs: &DocumentState, path: &Path) -> Self {
        Self {
            is_running: docs.document_saves.is_saving(path),
            last_failure: docs.document_saves.failure(path).map(str::to_owned),
        }
    }
}

impl DocumentStatus {
    /// The status of the document held under `key` at `path`, for a kind
    /// whose saves the records follow.
    pub(super) fn of_held(
        docs: &DocumentState,
        key: &DocumentKey,
        path: &Path,
        is_read_only: bool,
    ) -> Self {
        Self {
            is_unsaved: docs.is_held_dirty(key),
            save: SaveStatus::recorded(docs, path),
            is_read_only,
        }
    }
}

/// The status of the document held at `path`; `None` when no kind holds one.
pub(crate) fn document_status(docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
    document_kinds()
        .into_iter()
        .find_map(|kind| kind.status(docs, path))
}
