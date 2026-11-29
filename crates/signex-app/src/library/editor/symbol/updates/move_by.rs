//! Symbol editor — the Move Selection By dialog (#2602), the footprint
//! editor's (`footprint::updates::active_bar`, `move_by_*`) on the symbol.

use super::{SymEditor, mark_dirty};
use crate::library::editor::move_by::{MoveByEvent, MoveByInput};
use crate::library::messages::SymbolEditorMsg;

pub(super) fn apply_symbol_move_by(editor: &mut SymEditor, msg: SymbolEditorMsg) {
    match msg {
        // With nothing to move the dialog does not open.
        SymbolEditorMsg::MoveByOpen => {
            if crate::library::editor::symbol::state::selected_is_alignable(&editor.gui.selected) {
                editor.gui.move_by = Some(Default::default());
                editor.gui.active_bar_menu = None;
            }
        }
        SymbolEditorMsg::MoveBy(event) => on_event(editor, event),
        _ => {}
    }
}

fn on_event(editor: &mut SymEditor, event: MoveByEvent) {
    let Some(modal) = editor.gui.move_by.as_mut() else {
        return;
    };
    match event {
        MoveByEvent::XEdited(v) => modal.dx_buf = v,
        MoveByEvent::YEdited(v) => modal.dy_buf = v,
        MoveByEvent::Cancelled => editor.gui.move_by = None,
        MoveByEvent::Confirmed => match modal.parsed() {
            MoveByInput::Offset(dx, dy) => {
                move_selection_by(editor, dx, dy);
                editor.gui.move_by = None;
            }
            // #828: an `inf` offset would send the selection to infinity.
            // Move nothing and keep the dialog open; the Messages panel
            // names the box.
            MoveByInput::Refused => {}
            MoveByInput::NotANumber => editor.gui.move_by = None,
        },
    }
}

/// Shift the selection by `(dx, dy)` mm as one undo step; a move that moves
/// nothing records nothing.
fn move_selection_by(editor: &mut SymEditor, dx: f64, dy: f64) {
    let snapshot = editor.snapshot();
    let before = editor.primitive().clone();
    let selected = editor.gui.selected.clone();
    let view = editor.view();
    crate::library::editor::symbol::state::move_selected_by(
        editor.primitive_mut(),
        &selected,
        view,
        dx,
        dy,
    );
    if *editor.primitive() != before {
        editor.commit_history(snapshot);
        mark_dirty(editor);
    }
}
