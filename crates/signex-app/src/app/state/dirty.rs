//! The one owner of "this document has unsaved edits".
//!
//! One stored flag per document, and every other answer is derived from it:
//!
//! - a symbol or footprint draft stores it in its own editor, which flips it
//!   on every edit (the editor update modules hold no workspace state); a
//!   save snapshot resets that flag and records its undo depth as the
//!   draft's save point (`SavePoint`), so Undo back to it reads clean and
//!   Redo away from it dirty (#1854), and the path then rides in the set
//!   until the write lands;
//! - every other document (a schematic sheet, a PCB, a project file, a
//!   library manifest) is a path in
//!   [`DirtyDocuments`](crate::app::core::dirty_documents::DirtyDocuments), whether or not a
//!   tab shows it, so a parked engine stays marked after its tab closed;
//! - a Component editor keeps its flag in `DocumentState.row_drafts`, keyed by
//!   row, and reaches the tab bar through `tab_bar::dirty_tab_paths`. The flag
//!   follows a row undo history with a saved position (`RowHistory`, #1854),
//!   so Undo back to the saved row reads clean. The close, quit, reopen and Save
//!   All gates read that flag or a half-typed value in an edit buffer
//!   (`has_unsaved_edits`, #2132); Save refuses a value that does not parse;
//! - a `.snxprj` folds its General, rules and net-class histories under one
//!   saved cursor, the bytes the file holds (`dirty/project_history.rs`,
//!   #1854): a history step reads clean when the project encodes to them and
//!   nothing outside the histories marked it.
//!
//! Tabs, the title bar count, the quit and close gates, Save All and the
//! project tree all ask [`DocumentState::is_document_dirty`] or one of its
//! siblings, and every write goes through [`DocumentState::mark_document_dirty`],
//! [`DocumentState::mark_history_edit_dirty`], [`DocumentState::sync_history_dirty`],
//! [`DocumentState::mark_document_clean`], [`DocumentState::clear_document_dirty`]
//! or [`DocumentState::rekey_document_dirty`] (a project also has
//! `note_project_clean_state` and `sync_project_history_dirty`). The set
//! lives in `app/core/dirty_documents.rs`; its fields are visible only inside
//! `app`, and only this module and `dirty/project_history.rs` touch them.
//! Rationale and the failures the old three-way mirror caused:
//! docs/DIRTY_STATE.md.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::DocumentState;

mod project_history;

impl DocumentState {
    /// Does the document at `path` hold edits that are not on disk?
    pub fn is_document_dirty(&self, path: &Path) -> bool {
        self.dirty_docs.paths.contains(path) || self.editor_draft_is_dirty(path)
    }

    /// Is `path` in the stored dirty set (no editor draft consulted)? A
    /// draft's save in flight lives here after the snapshot cleared its flag.
    pub(crate) fn is_document_stored_dirty(&self, path: &Path) -> bool {
        self.dirty_docs.paths.contains(path)
    }

    /// The stored dirty set alone (no editor draft consulted).
    pub(crate) fn stored_dirty_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.dirty_docs.paths.iter()
    }

    /// Is any document dirty?
    pub fn has_dirty_documents(&self) -> bool {
        !self.unsaved_files().is_empty()
    }

    /// How many documents are dirty (the title bar's "N unsaved").
    pub fn dirty_document_count(&self) -> usize {
        self.unsaved_files().len()
    }

    /// Every dirty document's path: the stored set plus the dirty drafts.
    pub fn dirty_document_paths(&self) -> HashSet<PathBuf> {
        self.unsaved_files().into_iter().collect()
    }

    /// Paths of the symbol and footprint editors with unsaved edits, plus
    /// those whose save is in flight (the snapshot reset the editor flag, the
    /// write has not landed, and a failed write leaves the draft dirty). The
    /// one collector the quit, Close Project and Close Library prompts share.
    /// Discard cannot stop a save already in flight: that write still lands.
    pub fn dirty_primitive_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        let symbols = self.symbol_editors.iter().filter(|(_, e)| e.is_dirty());
        let footprints = self.footprint_editors.iter().filter(|(_, e)| e.is_dirty());
        let saving = self.dirty_docs.paths.iter().filter(|path| {
            self.symbol_editors.contains_key(*path) || self.footprint_editors.contains_key(*path)
        });
        let paths: HashSet<PathBuf> = symbols
            .map(|(path, _)| path.clone())
            .chain(footprints.map(|(path, _)| path.clone()))
            .chain(saving.cloned())
            .collect();
        paths.into_iter()
    }

    /// Record unsaved edits for `path`. A draft open at `path` owns the flag;
    /// any other document is added to the stored set.
    /// A schematic sheet or a project file also counts as a sheet edit for ERC
    /// (see [`Self::note_sheet_edit`]); any other document (PCB, library
    /// manifest) does not.
    pub fn mark_document_dirty(&mut self, path: &Path) {
        self.mark_dirty_inner(path, can_change_erc_results(path));
    }

    /// [`Self::mark_document_dirty`] for an edit that only changes how a sheet or
    /// project is shown (net colours, net classes): no finding can change.
    pub fn mark_document_dirty_display_only(&mut self, path: &Path) {
        self.mark_dirty_inner(path, false);
    }

    /// Hold the notebook or block diagram at `path` dirty without counting a
    /// change (ADR-0008 D7): a save of it landed while it still differs from
    /// what was written, or the caller already noted the change itself. A
    /// project file is held so too when its body table holds bodies its file
    /// does not yet (`app/project_bodies.rs`).
    pub(crate) fn hold_document_dirty(&mut self, path: &Path) {
        self.dirty_docs.paths.insert(path.to_path_buf());
        self.dirty_docs.external.insert(path.to_path_buf());
    }

    fn mark_dirty_inner(&mut self, path: &Path, affects_erc: bool) {
        self.note_document_changed(path);
        if let Some(editor) = self.symbol_editors.get_mut(path) {
            editor.mark_dirty();
        } else if let Some(editor) = self.footprint_editors.get_mut(path) {
            editor.mark_dirty();
        } else {
            self.dirty_docs.paths.insert(path.to_path_buf());
            self.dirty_docs.external.insert(path.to_path_buf());
            if affects_erc {
                self.note_sheet_edit();
            }
        }
    }

    /// The engine's history moved (an edit, an undo, a redo) on the sheet or
    /// board at `path`: it is dirty unless the history sits at its save point and
    /// nothing outside the history marked it. Undoing the only edit since the
    /// last save is clean again; redoing it is dirty again.
    pub fn sync_history_dirty(&mut self, path: &Path) {
        // A sheet's engine or a board's: the same rule for both.
        let Some(at_save_point) = self
            .engines
            .get(path)
            .map(|engine| engine.is_at_save_point())
            .or_else(|| {
                self.board_engine(path)
                    .map(|engine| engine.is_at_save_point())
            })
        else {
            return;
        };
        // A write that has not landed holds the sheet dirty: an Undo back to
        // the old save point during it would otherwise read clean while the
        // file is about to receive the newer snapshot. The completion
        // settles the mark (clean on a matching revision, re-synced else).
        let clean = at_save_point
            && !self.dirty_docs.external.contains(path)
            && !self.document_saves.is_saving(path);
        if clean {
            self.dirty_docs.paths.remove(path);
        } else {
            self.dirty_docs.paths.insert(path.to_path_buf());
        }
    }

    /// Where a newly opened symbol editor's `history_generation` starts. Each
    /// editor gets its own 2^32-step range, so a generation never repeats
    /// across editor instances and a delete warning raised on a closed editor
    /// reads stale on the reopened one (#1903).
    pub fn next_symbol_history_base(&mut self) -> u64 {
        let base = self.symbol_editors_opened << 32;
        self.symbol_editors_opened += 1;
        base
    }

    /// A schematic sheet changed: ERC results and the Variant Manager's parts
    /// read taken earlier no longer describe it.
    pub fn note_sheet_edit(&mut self) {
        self.sheet_edit_epoch += 1;
        self.sheet_content_epoch += 1;
    }

    /// A project history step changed the project's settings, not a sheet:
    /// ERC results taken earlier may no longer hold (rules, the sheet list),
    /// while a parts read checks the project inputs it was read with itself
    /// (#3135).
    pub fn note_project_edit(&mut self) {
        self.sheet_edit_epoch += 1;
    }

    /// A draft's save snapshot reset its edit flag, but the write has not
    /// landed: keep `path` dirty until [`Self::mark_document_clean`] says
    /// it did, so a quit, a tab close or a failed write still sees it.
    pub fn keep_document_dirty_until_saved(&mut self, path: &Path) {
        self.dirty_docs.paths.insert(path.to_path_buf());
    }

    /// A save landed for a snapshot older than the draft's newest edit: the
    /// editor flag now carries the dirt, so release the hold. A later
    /// rejected edit that gives the flag back as clean then makes the draft
    /// clean. A path no draft backs keeps its entry.
    pub fn release_save_hold(&mut self, path: &Path) {
        if self.symbol_editors.contains_key(path) || self.footprint_editors.contains_key(path) {
            self.dirty_docs.paths.remove(path);
        }
    }

    /// An edit recorded in the engine's history at `path` that no command
    /// path marked: dirty now, and clean again when undo returns to the save
    /// point. A path with no engine falls back to a plain dirty mark.
    pub fn mark_history_edit_dirty(&mut self, path: &Path) {
        if self.engines.contains_key(path) {
            // As `mark_dirty_inner` does for a sheet: ERC results taken
            // earlier no longer describe it.
            if can_change_erc_results(path) {
                self.note_sheet_edit();
            }
            self.sync_history_dirty(path);
        } else {
            self.mark_document_dirty(path);
        }
    }

    /// The document at `path` matches the disk (a save landed): clear every
    /// place that knew it dirty and make the engine's history position the
    /// point undo and redo return to as clean. A discard uses
    /// [`Self::clear_document_dirty`] instead: any engine left at `path`
    /// need not equal the file there.
    ///
    /// A symbol or footprint draft at `path` takes its CURRENT history depth
    /// as the save point, as an engine does: "matches the disk" names the
    /// content on screen, so a later Undo must not read clean at an older
    /// depth. A landed draft save, whose snapshot already set the point and
    /// whose editor may have moved on since, uses
    /// [`Self::mark_landed_draft_clean`].
    pub fn mark_document_clean(&mut self, path: &Path) {
        self.clear_saved_document_dirty(path);
        if let Some(engine) = self.engines.get_mut(path) {
            engine.mark_saved();
        }
        self.mark_board_saved(path);
        self.record_project_saved_state(path);
        if let Some(editor) = self.symbol_editors.get_mut(path) {
            editor.mark_saved();
        }
        if let Some(editor) = self.footprint_editors.get_mut(path) {
            editor.mark_saved();
        }
    }

    /// A draft save landed: clear every stored dirty mark and leave the
    /// draft's save point where the save snapshot put it (edits made while
    /// the write ran are past it and stay unsaved).
    pub fn mark_landed_draft_clean(&mut self, path: &Path) {
        self.clear_saved_document_dirty(path);
    }

    /// Clear every stored dirty mark of `path` without touching the engine's
    /// save point: for a discard, where an engine at `path` is not known to
    /// equal the file. A board parked for `path` goes with the mark. Unsaved
    /// content that goes is a change of the document, so a dirty document's
    /// revision moves (ADR-0008 D7); a clean one's does not.
    pub fn clear_document_dirty(&mut self, path: &Path) {
        if self.is_document_dirty(path) {
            self.note_document_changed(path);
        }
        self.clear_saved_document_dirty(path);
    }

    /// [`Self::clear_document_dirty`] for a save that landed: the document
    /// now matches its file and nothing of it changed, so its revision stays.
    pub(crate) fn clear_saved_document_dirty(&mut self, path: &Path) {
        self.parked_pcb_boards.remove(path);
        self.dirty_docs.paths.remove(path);
        self.dirty_docs.external.remove(path);
        self.dirty_docs.project_saved.remove(path);
        if let Some(editor) = self.symbol_editors.get_mut(path) {
            editor.set_dirty(false);
        }
        if let Some(editor) = self.footprint_editors.get_mut(path) {
            editor.set_dirty(false);
        }
    }

    /// Clear every dirty document whose path satisfies `matches`: one file
    /// kept under several spellings, or everything under a directory.
    pub fn mark_documents_clean_where(&mut self, matches: impl Fn(&Path) -> bool) {
        let hit: Vec<PathBuf> = self
            .dirty_document_paths()
            .into_iter()
            .filter(|path| matches(path))
            .collect();
        for path in hit {
            self.mark_document_clean(&path);
        }
    }

    /// Drop the dirty marks of every dirty document whose path satisfies
    /// `matches` without recording any saved state: a discard (excluded or
    /// deleted documents) wrote nothing, so no later undo may read clean.
    pub fn discard_documents_where(&mut self, matches: impl Fn(&Path) -> bool) {
        let hit: Vec<PathBuf> = self
            .dirty_document_paths()
            .into_iter()
            .filter(|path| matches(path))
            .collect();
        for path in hit {
            self.clear_document_dirty(&path);
        }
    }

    /// Move `from`'s stored dirty mark to `to` (a Save As or a rename re-keyed
    /// the document). Returns whether `from` was dirty. A draft's flag
    /// travels with its editor, which the caller re-keys; this moves the rest.
    pub fn rekey_document_dirty(&mut self, from: &Path, to: &Path) -> bool {
        let was_dirty = self.dirty_docs.paths.remove(from);
        if was_dirty {
            self.dirty_docs.paths.insert(to.to_path_buf());
        }
        // The cursor names the old file's bytes: unknown at the new key.
        self.dirty_docs.project_saved.remove(from);
        if self.dirty_docs.external.remove(from) {
            self.dirty_docs.external.insert(to.to_path_buf());
        }
        was_dirty
    }

    fn editor_draft_is_dirty(&self, path: &Path) -> bool {
        self.symbol_editors.get(path).is_some_and(|e| e.is_dirty())
            || self
                .footprint_editors
                .get(path)
                .is_some_and(|e| e.is_dirty())
    }
}

/// Whether a change to the document at `path` can change an ERC finding, by
/// the kind that claims the file. An edit of a `.standard_sch` or
/// `.standard_pro` file still does not count here (#2326).
fn can_change_erc_results(path: &Path) -> bool {
    use crate::app::file_extension::has_extension;
    let is_passed_over = ["standard_sch", "standard_pro"]
        .iter()
        .any(|extension| has_extension(path, extension));
    !is_passed_over
        && super::document_kinds::kinds_claiming(path).any(|kind| kind.changes_erc_results())
}
