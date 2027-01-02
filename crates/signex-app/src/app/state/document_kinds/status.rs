//! What a document says of itself, whatever its kind: the one answer the
//! document list, `query_document_holders` and Save All read.

use std::path::Path;

use super::document_kinds;
use crate::app::SheetReadOnly;
use crate::app::core::save_refusal::SaveRefusal;
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;

/// How a held document stands against its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentStatus {
    pub(crate) is_unsaved: bool,
    pub(crate) save: SaveStatus,
    /// Why it refuses edits, when how its file was read is the cause. A
    /// document that takes edits and only cannot be saved has none. Nor is an
    /// extension's lease one: it is a hold on the document, asked of the
    /// extension.
    pub(crate) read_only: Option<ReadOnly>,
    /// Why a save to its own place will be refused, by the function that save
    /// asks. `None` promises no save. A library's refusal is not in it: the
    /// mounts are not in [`DocumentState`], so the shell asks for that.
    pub(crate) save_refused: Option<SaveRefusal>,
}

/// What makes a held document read-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReadOnly {
    /// Written by a newer format, with its token.
    NewerFormat(String),
    /// A sheet of the device library named, edited there.
    LibraryDevice(String),
    /// A sheet whose symbol bodies wait for its project.
    BodiesPending,
    /// Repaired as it was read: a person's Save writes the repair and ends
    /// this.
    Repaired,
}

impl ReadOnly {
    /// The cause the edit refusal of a sheet finds.
    pub(super) fn of_sheet(cause: SheetReadOnly<'_>) -> Self {
        match cause {
            SheetReadOnly::LibraryDevice(library) => Self::LibraryDevice(library.to_owned()),
            SheetReadOnly::Format("") => Self::BodiesPending,
            SheetReadOnly::Format(token) => Self::NewerFormat(token.to_owned()),
        }
    }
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
        read_only: Option<ReadOnly>,
        save_refused: Option<SaveRefusal>,
    ) -> Self {
        Self {
            is_unsaved: docs.is_held_dirty(key),
            save: SaveStatus::recorded(docs, path),
            read_only,
            save_refused,
        }
    }
}

/// The status of the document held at `path`; `None` when no kind holds one.
pub(crate) fn document_status(docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
    document_kinds()
        .into_iter()
        .find_map(|kind| kind.status(docs, path))
}
