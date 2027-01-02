//! What a document just read for an open is held as (ADR-0006), as core
//! operations of [`DocumentState`]: whether it goes in at all, its tab, and
//! whether it opens unsaved because loading repaired it. Whether the file is
//! read is `document_open.rs`; a sheet's engine goes in through
//! `document_load/`, a file read again through `reread_landing.rs`.
//!
//! The app side, which reads, says the repairs and shows the tab, is
//! `handlers/document_files/open_read.rs` and `install_loaded.rs`,
//! `load_gateway.rs`, `symbol_repairs.rs` and `block_diagram/io.rs`.

use std::path::{Path, PathBuf};

use signex_library::{FootprintFile, SymbolFile};
use signex_types::block_diagram::ReadBlockDiagram;
use signex_types::pcb::PcbBoard;

use super::DocumentState;
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::{FootprintDocument, SymbolDocument, TabKind};
use crate::persist::ContentHash;

/// Whether a sheet or board differs from its file after loading repaired it,
/// so that it is unsaved. One that is read-only cannot be saved: a repair to
/// it stays a report.
pub(crate) fn repair_is_unsaved(has_repairs: bool, is_read_only: bool) -> bool {
    has_repairs && !is_read_only
}

impl DocumentState {
    /// The symbol file read from `path` opens in a new active tab, named
    /// after the file.
    pub(crate) fn open_read_symbol(&mut self, path: PathBuf, file: SymbolFile) {
        let title = (path.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                if !file.display_name.is_empty() {
                    file.display_name.clone()
                } else {
                    file.symbols[0].name.clone()
                }
            });
        let mut editor = SymbolDocument::new(path.clone(), file);
        editor.draft.history_generation = self.next_symbol_history_base();
        let is_new = !self.holds_document(&path);
        self.symbol_editors.insert(path.clone(), editor);
        if is_new {
            self.note_document_opened(&path);
        }
        let kind = TabKind::SymbolEditor(path.clone());
        self.show_in_new_tab(path, title, kind);
    }

    /// The symbol file at `path`, just opened, was repaired as it was read
    /// (`has_repairs`): it is unsaved and takes no edit until it is saved, so
    /// the file is never rewritten unasked (#3129). Whether that is so.
    pub(crate) fn settle_opened_symbol(&mut self, path: &Path, has_repairs: bool) -> bool {
        if !has_repairs {
            return false;
        }
        let Some(editor) = self.symbol_editors.get_mut(path) else {
            return false;
        };
        editor.draft.open_repaired(SymbolDocument::HISTORY_DEPTH);
        self.mark_document_dirty(path);
        true
    }

    /// The footprint file read from `path` opens in a new active tab.
    /// `is_snap_enabled` is the person's own switch, which a new editor
    /// follows (HI-23).
    pub(crate) fn open_read_footprint(
        &mut self,
        path: PathBuf,
        file: FootprintFile,
        is_snap_enabled: bool,
    ) {
        // A library names a footprint file by the footprint's uuid, which
        // says nothing to the user: the tab shows the footprint's name then.
        let title = (path.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned())
            .filter(|stem| uuid::Uuid::parse_str(stem).is_err())
            .unwrap_or_else(|| file.footprints[0].name.clone());
        // The `FootprintFile` envelope stays with the editor, so saves keep
        // `file_uuid` and the other footprints of the file.
        let editor =
            FootprintDocument::new(path.clone(), file).with_global_snap_disabled(!is_snap_enabled);
        let is_new = !self.holds_document(&path);
        self.footprint_editors.insert(path.clone(), editor);
        if is_new {
            self.note_document_opened(&path);
        }
        let kind = TabKind::FootprintEditor(path.clone());
        self.show_in_new_tab(path, title, kind);
    }

    /// The board read from `path` is held in a new tab, the last one. `false`:
    /// a board is open there already and is kept, and the one just read goes
    /// (#2971).
    pub(crate) fn hold_read_board(&mut self, path: &Path, title: String, board: PcbBoard) -> bool {
        let project_id = self.project_for_path(path).map(|project| project.id);
        let engine = self.new_board_engine(path, board);
        if (self.push_pcb_tab(title, path.to_path_buf(), project_id, engine)).is_err() {
            return false;
        }
        // An earlier run's recovery copy of this board (#1185): autosave is
        // held back and `update` starts the check, as for a sheet.
        self.autosave.begin_check(path);
        self.recovery_check_due.push(path.to_path_buf());
        true
    }

    /// The board at `path` is open. One that loading repaired
    /// (`is_repaired`) is unsaved: its file still holds what was repaired
    /// (#1886).
    pub(crate) fn settle_opened_board(&mut self, path: &Path, is_repaired: bool) {
        if is_repaired {
            self.mark_document_dirty(path);
        }
    }

    /// Hold the block diagram `read` from `path`, whose bytes hash to `hash`.
    /// `false`: one is held there already (a New of the same name, an earlier
    /// read) and keeps its edits.
    pub(crate) fn hold_read_diagram(
        &mut self,
        path: &Path,
        read: ReadBlockDiagram,
        hash: ContentHash,
    ) -> bool {
        let editors = &mut self.block_diagrams.editors;
        if editors.contains_key(path) {
            return false;
        }
        editors.insert(path.to_path_buf(), BlockDiagramEditor::opened(read));
        // Seen now, tab or not: a copy opened later yields to it.
        self.note_block_diagram_seen(path);
        self.document_saves
            .set_baseline_from_read(path.to_path_buf(), hash);
        true
    }

    /// The diagram just held at `path` is due the check for an earlier run's
    /// recovery copy. One that takes no edit is not offered its copy, which
    /// stays.
    pub(crate) fn owe_read_diagram_check(&mut self, path: &Path) {
        let editor = self.block_diagrams.editors.get(path);
        if editor.is_some_and(|editor| !editor.is_read_only()) {
            self.owe_recovery_check(path);
        }
    }
}

#[cfg(test)]
#[path = "first_reads_tests.rs"]
mod tests;
