//! The open Component rows of the app (#2326 slice 4a R2c): drafts in the
//! core map `DocumentState::row_drafts`, views in `LibraryState::editors`.
//! A caller that holds other borrows of `self` uses the functions in
//! `library/state/row_editor.rs` on the two fields instead.

use crate::library::state::{
    self as library_state, ComponentPreviewState, EditorAddress, RowEditor, RowEditorMut,
};

use super::Signex;

impl Signex {
    /// The open row at `address`, for reading.
    pub fn row_editor(&self, address: &EditorAddress) -> Option<RowEditor<'_>> {
        library_state::row_editor(
            &self.document_state.row_drafts,
            &self.library.editors,
            address,
        )
    }

    /// The open row at `address`, for editing.
    pub fn row_editor_mut(&mut self, address: &EditorAddress) -> Option<RowEditorMut<'_>> {
        library_state::row_editor_mut(
            &mut self.document_state.row_drafts,
            &mut self.library.editors,
            address,
        )
    }

    /// Unsaved work in the row open at `address`; the one gate every
    /// prompt, park and refusal asks (`row_has_unsaved_edits`).
    pub fn row_has_unsaved_edits(&self, address: &EditorAddress) -> bool {
        library_state::row_has_unsaved_edits(
            &self.document_state.row_drafts,
            &self.library.editors,
            address,
        )
    }

    /// Open `editor` at `address`, draft and view; a row already open there
    /// is replaced.
    pub fn open_row_editor(&mut self, address: EditorAddress, editor: ComponentPreviewState) {
        library_state::open_row_editor(
            &mut self.document_state.row_drafts,
            &mut self.library.editors,
            address,
            editor,
        );
    }

    /// Close the row at `address`, draft and view.
    pub fn close_row_editor(&mut self, address: &EditorAddress) {
        library_state::close_row_editor(
            &mut self.document_state.row_drafts,
            &mut self.library.editors,
            address,
        );
    }

    /// The views follow the core map; run after every update.
    pub(crate) fn reconcile_row_views(&mut self) {
        library_state::reconcile_views(&self.document_state.row_drafts, &mut self.library.editors);
    }
}
