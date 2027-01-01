//! What the save records keep of a file's write through the document store
//! (write-ledger.md, Stage D), as core operations of [`DocumentState`]. The
//! app side, which begins and performs the writes, is
//! `handlers/document_files/file_store_save.rs`.

use std::path::{Path, PathBuf};

use super::DocumentState;
use super::scope::{CaseFold, path_key_with};
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::persist::{ContentHash, DocumentSaveJob, QueuedAfter, SeenVersion};

/// What the store's answer to a file's write means for the save records.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FileWriteLanding {
    pub(crate) is_written: bool,
    /// The bytes were made from what the file held, not from a document.
    pub(crate) is_edit: bool,
    /// The save of an open document, whose own completion finishes it.
    pub(crate) is_document_save: bool,
    /// The hash of the bytes a write carried whose answer was lost.
    pub(crate) lost: Option<ContentHash>,
    /// What the store found instead of the expected version.
    pub(crate) seen: Option<SeenVersion>,
}

impl DocumentState {
    /// A store write of `path` begins: its job, whose bytes its worker sets,
    /// expects the document's baseline.
    pub(crate) fn begin_file_write_job(&mut self, path: &Path) -> DocumentSaveJob {
        let saves = &mut self.document_saves;
        let recorded = saves.baseline(path);
        saves.store_write_started(path);
        saves
            .begin(path.to_path_buf(), Vec::new())
            .expecting(recorded)
    }

    /// The store write of `path` ended as `landing`: how the save queued
    /// behind it goes on.
    pub(crate) fn file_write_ended(
        &mut self,
        path: &Path,
        landing: FileWriteLanding,
    ) -> QueuedAfter {
        let saves = &mut self.document_saves;
        if let Some(seen) = landing.seen {
            saves.note_seen_version(path, seen);
        }
        let after = saves.store_write_ended(path, landing.lost);
        if landing.is_written {
            saves.clear_failure(path);
        }
        if landing.is_written && !landing.is_edit {
            saves.store_write_verified(path);
        }
        if landing.is_edit {
            // The baseline alone says what the document knows: an edit kept
            // whatever the file held, an outside change included.
            saves.forget_own_write_hashes(path);
        }
        if !landing.is_document_save {
            saves.finish(path);
        }
        after
    }

    /// The open block diagram whose file `path` names under the case rule
    /// `fold`.
    pub(crate) fn open_diagram_at(
        &self,
        path: &Path,
        fold: CaseFold,
    ) -> Option<(&PathBuf, &BlockDiagramEditor)> {
        let key = path_key_with(path, fold);
        (self.block_diagrams.editors.iter()).find(|(open, _)| path_key_with(open, fold) == key)
    }

    /// The save of the block diagram at `path` runs: another is refused
    /// until it lands.
    pub(crate) fn note_diagram_saving(&mut self, path: &Path) {
        self.block_diagrams.saving.insert(path.to_path_buf());
    }

    /// A new document starts at `path`: nothing an earlier one read or wrote
    /// there is its own, so its first save replaces no file.
    pub(crate) fn forget_file_records(&mut self, path: &Path) {
        self.document_saves.forget_disk_records(path);
    }
}
