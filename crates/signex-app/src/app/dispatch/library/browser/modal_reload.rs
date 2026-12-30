//! "Reload saved version" on the Library Browser edit modal: after a save
//! was refused because someone else saved the row first, replace the
//! modal's draft with the stored row and its revision.

use super::*;

impl Signex {
    /// Re-seed the open edit modal of `library_path` from the row the
    /// library stores now, dropping the draft. A row that cannot be read
    /// keeps the draft and says why.
    pub(super) fn reload_edit_modal_from_server(
        &mut self,
        library_path: &std::path::Path,
        address: EditorAddress,
    ) {
        reload_edit_modal_from_server(self, library_path, address)
    }
}

fn reload_edit_modal_from_server(
    app: &mut Signex,
    library_path: &std::path::Path,
    address: EditorAddress,
) {
    let read = app
        .library
        .access_to(library_path, &asker_of(app))
        .and_then(|library| library.read_row(&address.table, address.row_id));
    match read {
        Ok(row) => {
            if let Some(state) = app.library.library_browsers.get_mut(library_path) {
                state.edit_modal = Some(EditRowModalState::new(address, row));
            }
        }
        Err(e) => {
            if let Some(state) = app.library.library_browsers.get_mut(library_path)
                && let Some(modal) = state.edit_modal.as_mut()
            {
                modal.reload_confirming = false;
                modal.error = Some(format!("could not reload the row: {e}"));
            }
        }
    }
}
