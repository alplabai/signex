//! Grid Manager edits as document edits (#3284): the live list
//! (`state.grids`) is stored in the file (`FootprintFile::grids`), so an
//! edit is one undo step, marks the draft changed and is saved as
//! `snxfpt/1.10` while the list differs from the defaults. Undo and redo
//! bring the list back through `FootprintEditorState::use_stored_grids`.

use signex_library::FpGrid;

use super::state::FootprintEditorState;
use crate::app::FootprintDocument;

/// Run `edit` on the editor state as one undo step and store the list in the
/// file. `edit` says whether it changed anything; only then is a step
/// recorded. With a `key`, repeated edits of the same field share one step.
pub(crate) fn edit_grids(
    editor: &mut FootprintDocument,
    key: Option<(&'static str, u128)>,
    edit: impl FnOnce(&mut FootprintEditorState) -> bool,
) -> bool {
    editor.record_edit(key, |editor| {
        if !edit(&mut editor.gui.state) {
            return false;
        }
        let list = editor.gui.state.stored_grids();
        // The defaults are stored as nothing, so an untouched file stays equal
        // to what was read.
        editor.draft.file.grids = if list == FpGrid::default_list() {
            Vec::new()
        } else {
            list
        };
        editor.mark_dirty();
        editor.gui.canvas_cache.clear();
        true
    })
}
