//! What the answer to a write leaves in the component rows that are open, as
//! core operations of [`DocumentState`]. The rules of one row are in
//! `library/state/row_saves.rs`. The library's own answers (its edit locks, a
//! table being renamed, where a SPICE model lives) are asked by the shell
//! (`dispatch/library/`).

use std::path::Path;

use signex_library::{ComponentRow, RowId, SimModel};

use super::DocumentState;
use crate::library::state::EditorAddress;

impl DocumentState {
    /// Whether a row of the library at `library` is being written. Its table
    /// keeps its name until then.
    pub(crate) fn writes_a_row_of(&self, library: &Path) -> bool {
        (self.row_drafts.iter())
            .any(|(at, draft)| at.library_path == library && draft.is_being_written())
    }

    /// The row at `address` was stored as `row` at `revision`, with the PDFs
    /// `saved_hashes` and the model `saved_sim`. Whether it was edited since
    /// the save started; `None` when it is not open any more.
    pub(crate) fn row_save_landed(
        &mut self,
        address: &EditorAddress,
        mut row: ComponentRow,
        saved_hashes: &[String],
        saved_sim: Option<&SimModel>,
        revision: Option<u64>,
    ) -> Option<bool> {
        row.server_revision = revision;
        let draft = self.row_drafts.get_mut(address)?;
        Some(draft.save_landed(row, saved_hashes, saved_sim))
    }

    /// The save of the row at `address` was refused or failed: it is no longer
    /// saving, and offers "Reload saved version" when the stored row moved on
    /// (`row_changed`).
    pub(crate) fn row_save_failed(&mut self, address: &EditorAddress, row_changed: bool) {
        if let Some(draft) = self.row_drafts.get_mut(address) {
            draft.abort_save();
            draft.stale_base |= row_changed;
        }
    }

    /// A Save All's write of the row at `address` stopped without an answer;
    /// `stored_as` as in `RowDraft::save_stopped`.
    pub(crate) fn row_save_stopped(&mut self, address: &EditorAddress, stored_as: Option<u64>) {
        if let Some(draft) = self.row_drafts.get_mut(address) {
            draft.save_stopped(stored_as);
        }
    }

    /// The bind of a primitive to the row at `address` was stored at a
    /// revision, or was not: the row is then unsaved, and out of date when the
    /// error says that the stored row moved on.
    pub(crate) fn row_bind_landed(
        &mut self,
        address: &EditorAddress,
        outcome: Result<Option<u64>, bool>,
    ) {
        let Some(draft) = self.row_drafts.get_mut(address) else {
            return;
        };
        draft.binding_primitive = false;
        match outcome {
            // Keep the editor's base revision current, or its next save
            // would be refused as stale.
            Ok(revision) => draft.row.server_revision = revision,
            Err(row_changed) => {
                // The bound row never reached disk: no clean mark holds.
                draft.history.forget();
                draft.dirty = true;
                draft.stale_base |= row_changed;
            }
        }
    }

    /// The open ones among `rows` of the library at `library` that hold
    /// unsaved work, or (not `unsaved`) those that hold none.
    pub(crate) fn open_rows_of(
        &self,
        library: &Path,
        rows: &[RowId],
        unsaved: bool,
        has_typed_text: impl Fn(&EditorAddress) -> bool,
    ) -> Vec<EditorAddress> {
        (self.row_drafts.iter())
            .filter(|(at, draft)| {
                at.library_path == library
                    && rows.contains(&at.row_id)
                    && draft.has_unsaved_work(has_typed_text(at)) == unsaved
            })
            .map(|(at, _)| at.clone())
            .collect()
    }

    /// `rows` of the library at `library` were written by something else than
    /// their own editors. An open copy keeps its old base until a reload lands
    /// (which yields to an edit typed first), so its saved position names
    /// content the library no longer stores: undo must not read it clean. One
    /// whose own save runs is left alone.
    pub(crate) fn forget_saved_positions(&mut self, library: &Path, rows: &[RowId]) {
        for (at, draft) in &mut self.row_drafts {
            if at.library_path == library && rows.contains(&at.row_id) && draft.saving_row.is_none()
            {
                draft.history.forget();
            }
        }
    }
}
