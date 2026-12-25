//! Undo / redo in a Component editor tab (#1854).
//!
//! The tab keeps its own row history (`ComponentPreviewState::history`), so
//! Ctrl+Z / Ctrl+Y there step the row and never reach a schematic engine.

use crate::app::Signex;
use crate::library::state::EditorAddress;

impl Signex {
    /// `(can_undo, can_redo)` of the Component editor at `address`: an edit
    /// to step, or (undo only) half-typed text to drop.
    pub(crate) fn component_history_of(&self, address: &EditorAddress) -> (bool, bool) {
        component_history_of(self, address)
    }

    /// Undo or redo one edit of the Component editor at `address`.
    pub(crate) fn step_component_editor_at(&mut self, address: &EditorAddress, undo: bool) -> bool {
        step_component_editor_at(self, address, undo)
    }
}

fn component_history_of(app: &Signex, address: &EditorAddress) -> (bool, bool) {
    app.row_editor(address)
        .map_or((false, false), |e| (e.can_undo_step(), e.can_redo_step()))
}

fn step_component_editor_at(app: &mut Signex, address: &EditorAddress, undo: bool) -> bool {
    // The row lives in its library: a lease on the library holds it (#3076).
    let kind = crate::app::document_lease::step_kind(undo);
    if app.refuse_if_leased(&address.library_path, kind).is_some() {
        return false;
    }
    let Some(mut editor) = app.row_editor_mut(address) else {
        return false;
    };
    let moved = editor.step_history(undo);
    if moved {
        app.refresh_panel_ctx();
    }
    moved
}
