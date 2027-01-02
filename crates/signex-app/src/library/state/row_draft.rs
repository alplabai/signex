//! The core-bound half of a Component Preview (ADR-0006, "Core and adapter
//! state"; epic #2326 slice 4a): the row, its history, its dirty state and
//! its save bookkeeping. The GUI half is `RowEditorView`; drafts sit in the
//! core map `DocumentState::row_drafts` and views in `LibraryState::editors`
//! under one key (`row_editor.rs`), bundled as a
//! `ComponentPreviewState` only while a row is opened or reloaded. No field
//! may name an iced or canvas type: the
//! `RowDraft` and `RowHistory` lines of `scripts/uifree-state.txt` count
//! their fields (the module itself is not a listed UI-free module).

use std::collections::HashMap;

use signex_library::{ComponentRow, PdfAsset, SimModel};

use super::EditorAddress;
use super::preview_history::RowHistory;

#[derive(Debug)]
pub struct RowDraft {
    /// Mutable working copy of the row. `Save` calls
    /// `adapter.update_row(&table, &row, "edit message")`.
    pub row: ComponentRow,
    /// Resolved SimModel — `None` when the Simulation tab hasn't been
    /// visited yet or no sim is bound.
    pub sim: Option<SimModel>,
    /// `sim` was edited and not yet written: the row's Save writes it with
    /// the row (#3259). An unedited model is not rewritten.
    pub has_unsaved_sim: bool,
    /// `sim` as it was read from (or last saved to) the library; `None` for
    /// a model made here. A model write is refused when the stored model
    /// no longer matches it (#3259).
    pub sim_base: Option<SimModel>,
    /// The id of the library this row lives in, set by the dispatcher
    /// before each edit: a new SPICE model is created there (#3259). An
    /// operand of that draft edit, so it sits with the draft it edits.
    pub home_library_id: Option<uuid::Uuid>,
    /// True if any inline form edit has been applied since the last
    /// save. Drives the close-tab dirty prompt.
    pub dirty: bool,
    /// The last save was refused because someone else saved the row
    /// first: the working copy's base revision is behind the server's.
    /// Surfaces the "Reload saved version" action.
    pub stale_base: bool,
    /// PDFs picked for a pinned datasheet and not yet saved (#1332): the
    /// bytes wait here, keyed by hash, until the row's Save writes them
    /// to the library and commits them with the row. Nothing touches the
    /// disk at pick time.
    pub staged_datasheets: HashMap<String, PdfAsset>,
    /// The row as it was when Save was pressed, while that save's PDFs are
    /// still being written. Set means a save is running: a second Save and
    /// a reload are refused, and the save commits this copy, so edits made
    /// meanwhile stay unsaved and the editor stays dirty.
    pub saving_row: Option<ComponentRow>,
    /// Stamp of the save `saving_row` belongs to (`DocumentSaves::mint_generation`),
    /// so the completion of an older save (the editor was closed and
    /// reopened meanwhile) cannot act on a newer one. `0` until a save starts.
    pub saving_generation: u64,
    /// The Save All (its batch id) the running save belongs to: its outcome
    /// is recorded for that flow's settle step
    /// (`LibraryState::batch_row_failures`) instead of raising its own card.
    pub saving_batch: Option<u64>,
    /// A primitive bind (#893) is being written on a worker. It moves the
    /// row's revision, so a Save or a reload started meanwhile is refused
    /// until the result is in.
    pub binding_primitive: bool,
    /// Bumped by [`Self::mark_dirty`] and [`Self::note_edit`], so a read that
    /// was planned before an edit can tell the edit happened, whichever
    /// field it touched, and from wherever it came. View-only events never
    /// bump it.
    pub edit_epoch: u64,
    /// Undo / redo of `row` with its saved position (#1854): `dirty` follows
    /// it (see [`Self::sync_dirty`]).
    pub history: RowHistory,
    /// Bumped by every [`Self::mark_dirty`], so `finish_edit` can tell an
    /// inline edit dirtied the preview.
    pub(super) dirty_marks: u64,
}

impl RowDraft {
    /// A draft of a freshly-loaded row: clean, nothing staged or saving.
    pub fn from_row(row: ComponentRow) -> Self {
        Self {
            row,
            sim: None,
            has_unsaved_sim: false,
            sim_base: None,
            home_library_id: None,
            dirty: false,
            stale_base: false,
            staged_datasheets: HashMap::new(),
            saving_row: None,
            saving_generation: 0,
            saving_batch: None,
            binding_primitive: false,
            edit_epoch: 0,
            history: RowHistory::at_start(),
            dirty_marks: 0,
        }
    }

    /// The one answer to "does this row hold unsaved work": its dirty flag,
    /// or text typed into its view that has not parsed yet (`has_typed_text`,
    /// #2132).
    pub(crate) fn has_unsaved_work(&self, has_typed_text: bool) -> bool {
        self.dirty || has_typed_text
    }

    /// Whether the draft stays held once its tab closes: with unsaved work,
    /// unless the person gave that up (not `parks_unsaved`). Save All and
    /// Close Library then find it.
    pub(crate) fn stays_after_its_tab(&self, parks_unsaved: bool, has_typed_text: bool) -> bool {
        parks_unsaved && self.has_unsaved_work(has_typed_text)
    }

    /// The staged PDFs the row still pins, for the save to write. A PDF
    /// that was picked and then replaced or removed is not written.
    pub fn staged_assets_in_use(&self) -> Vec<PdfAsset> {
        self.staged_assets_pinned_by(&self.row)
    }

    /// The staged PDFs `row` pins.
    pub fn staged_assets_pinned_by(&self, row: &ComponentRow) -> Vec<PdfAsset> {
        let mut used: Vec<PdfAsset> = row
            .documents()
            .iter()
            .filter_map(|doc| match &doc.source {
                signex_library::DatasheetRef::HashPinned { hash, .. } => {
                    self.staged_datasheets.get(hash).cloned()
                }
                signex_library::DatasheetRef::Url { .. } => None,
            })
            .collect();
        used.sort_by(|a, b| a.hash.cmp(&b.hash));
        used.dedup_by(|a, b| a.hash == b.hash);
        used
    }

    /// Drop staged PDFs nothing needs any more. A PDF stays staged while
    /// the live row pins it or the copy being saved (`saving_row`) does,
    /// so a pick made during a save cannot strip the saved copy's bytes.
    pub fn prune_staged_datasheets(&mut self) {
        let mut keep = self.staged_assets_in_use();
        if let Some(saving) = &self.saving_row {
            keep.extend(self.staged_assets_pinned_by(saving));
        }
        // An undo or redo can pin a replaced PDF again.
        for row in self.history.rows() {
            keep.extend(self.staged_assets_pinned_by(row));
        }
        self.staged_datasheets
            .retain(|hash, _| keep.iter().any(|a| &a.hash == hash));
    }

    /// The preview's content was edited: it has unsaved work, and a read
    /// planned before this (a reload) no longer describes it.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.dirty_marks += 1;
        self.note_edit();
    }

    /// Record an edit that is not (yet) unsaved work, such as a bind that is
    /// already being written, or half-typed text.
    pub fn note_edit(&mut self) {
        self.edit_epoch += 1;
    }
}

/// The rows `include` accepts that hold unsaved work, sorted by address.
/// `has_typed_text` as in [`RowDraft::has_unsaved_work`].
pub(super) fn unsaved_rows(
    drafts: &HashMap<EditorAddress, RowDraft>,
    has_typed_text: impl Fn(&EditorAddress) -> bool,
    include: impl Fn(&EditorAddress) -> bool,
) -> Vec<EditorAddress> {
    let mut rows: Vec<EditorAddress> = (drafts.iter())
        .filter(|(at, draft)| draft.has_unsaved_work(has_typed_text(at)) && include(at))
        .map(|(at, _)| at.clone())
        .collect();
    rows.sort_by(|a, b| {
        a.library_path
            .cmp(&b.library_path)
            .then_with(|| a.table.cmp(&b.table))
            .then_with(|| a.row_id.cmp(&b.row_id))
    });
    rows
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use signex_library::RowId;

    use super::{RowDraft, unsaved_rows};
    use crate::library::component_preview::test_row;
    use crate::library::state::EditorAddress;

    #[test]
    fn the_rows_with_unsaved_work_are_listed_in_address_order() {
        let id = RowId::from_uuid(test_row().row_id);
        let at = |table: &str| EditorAddress::new(PathBuf::from("/lib/t.snxlib"), table.into(), id);
        let mut drafts: HashMap<_, _> = ["d", "c", "b", "a"]
            .map(|table| (at(table), RowDraft::from_row(test_row())))
            .into();
        for table in ["d", "b"] {
            drafts.get_mut(&at(table)).expect("open").mark_dirty();
        }
        let typed = at("c");
        let listed = unsaved_rows(&drafts, |row| *row == typed, |row| row.table != "d");
        assert_eq!(listed, [at("b"), at("c")]);
    }

    #[test]
    fn typed_text_alone_is_unsaved_work() {
        let mut draft = RowDraft::from_row(test_row());
        assert!(!draft.has_unsaved_work(false));
        assert!(draft.has_unsaved_work(true));
        draft.mark_dirty();
        assert!(draft.has_unsaved_work(false));
    }

    #[test]
    fn a_row_outlives_its_tab_only_with_unsaved_work_the_person_keeps() {
        let draft = RowDraft::from_row(test_row());
        assert!(draft.stays_after_its_tab(true, true));
        assert!(!draft.stays_after_its_tab(true, false), "nothing unsaved");
        assert!(!draft.stays_after_its_tab(false, true), "given up");
    }

    #[test]
    fn typed_text_is_dropped_by_an_undo_and_holds_back_a_redo() {
        let mut draft = RowDraft::from_row(test_row());
        assert_eq!(draft.steps(false), (false, false));
        assert_eq!(draft.steps(true), (true, false));

        let scope = draft.begin_edit();
        draft.row.description = "changed".to_string();
        draft.mark_dirty();
        draft.finish_edit(scope);
        assert!(draft.step(true, true), "the text goes");
        assert_eq!(draft.row.description, "changed", "the edit stays");

        assert!(draft.step(true, false));
        assert_ne!(draft.row.description, "changed");
        assert_eq!(draft.steps(false), (false, true));
        assert_eq!(draft.steps(true), (true, false));
        let edits = draft.edit_epoch;
        assert!(!draft.step(false, true), "the text waits");
        assert_eq!(draft.edit_epoch, edits);
        assert!(draft.step(false, false));
        assert_eq!(draft.row.description, "changed");
    }
}
