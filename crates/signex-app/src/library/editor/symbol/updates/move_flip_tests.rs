//! #2602: Move Selection (through the Move Selection By dialog) and Flip
//! Selection, from the symbol menu rows, each record one undo step; a move
//! or flip that changes nothing records none.

use std::path::PathBuf;

use signex_library::{PinOrientation, Symbol, SymbolFile};

use super::apply_symbol_primitive_edit;
use crate::app::SymbolDocument;
use crate::library::editor::move_by::MoveByEvent;
use crate::library::editor::symbol::SymbolSelection;
use crate::library::messages::SymbolEditorMsg;

/// An editor with one pin at (2.5, 0) pointing right, selected.
fn editor_with_selected_pin() -> SymbolDocument {
    let mut symbol = Symbol::empty("Sym1");
    let mut pin = signex_library::SymbolPin::new("1", "PIN1");
    pin.position = [2.5, 0.0];
    pin.orientation = PinOrientation::Right;
    pin.length = 2.5;
    symbol.pins.push(pin);
    let mut editor =
        SymbolDocument::new(PathBuf::from("Lib.snxsym"), SymbolFile::from_symbol(symbol));
    editor.gui.selected = Some(SymbolSelection::Pin(0));
    editor
}

/// `msg` as the menu row sends it.
fn from_menu(editor: &mut SymbolDocument, msg: SymbolEditorMsg) {
    apply_symbol_primitive_edit(editor, SymbolEditorMsg::ContextMenuAction(Box::new(msg)));
}

fn move_by(editor: &mut SymbolDocument, dx: &str, dy: &str) {
    from_menu(editor, SymbolEditorMsg::MoveByOpen);
    assert!(
        editor.gui.move_by.is_some(),
        "Move Selection opens the dialog"
    );
    for event in [
        MoveByEvent::XEdited(dx.to_string()),
        MoveByEvent::YEdited(dy.to_string()),
        MoveByEvent::Confirmed,
    ] {
        apply_symbol_primitive_edit(editor, SymbolEditorMsg::MoveBy(event));
    }
}

#[test]
fn move_selection_moves_by_the_typed_offset_as_one_undo_step() {
    let mut editor = editor_with_selected_pin();
    move_by(&mut editor, "1.5", "-2");

    assert_eq!(editor.primitive().pins[0].position, [4.0, -2.0]);
    assert!(editor.gui.move_by.is_none(), "Move closes the dialog");
    assert_eq!(editor.draft.history.undo_len(), 1);
    assert!(editor.is_dirty());

    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::Undo);
    assert_eq!(editor.primitive().pins[0].position, [2.5, 0.0]);
}

#[test]
fn a_zero_move_or_a_cancel_records_nothing() {
    let mut editor = editor_with_selected_pin();
    move_by(&mut editor, "0", "0");
    from_menu(&mut editor, SymbolEditorMsg::MoveByOpen);
    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::MoveBy(MoveByEvent::Cancelled));

    assert!(editor.gui.move_by.is_none());
    assert!(!editor.draft.history.can_undo());
    assert!(!editor.is_dirty());
}

#[test]
fn move_selection_does_not_open_with_nothing_selected() {
    let mut editor = editor_with_selected_pin();
    editor.gui.selected = None;
    from_menu(&mut editor, SymbolEditorMsg::MoveByOpen);
    assert!(editor.gui.move_by.is_none());
}

/// A refused offset (#828) moves nothing and keeps the dialog open.
#[test]
fn an_infinite_offset_keeps_the_dialog_open() {
    let mut editor = editor_with_selected_pin();
    move_by(&mut editor, "inf", "0");
    assert!(editor.gui.move_by.is_some());
    assert_eq!(editor.primitive().pins[0].position, [2.5, 0.0]);
    assert!(!editor.draft.history.can_undo());
}

/// The pin covers x 2.5 to 5: it flips about x 3.75, so its connection
/// point lands on 5 and it points left.
#[test]
fn flip_selection_flips_about_the_selection_centre_as_one_undo_step() {
    let mut editor = editor_with_selected_pin();
    from_menu(&mut editor, SymbolEditorMsg::FlipSelected);

    let pin = &editor.primitive().pins[0];
    assert_eq!(pin.position, [5.0, 0.0]);
    assert_eq!(pin.orientation, PinOrientation::Left);
    assert_eq!(editor.draft.history.undo_len(), 1);
    assert!(editor.gui.context_menu.is_none(), "the row closes the menu");

    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::Undo);
    let pin = &editor.primitive().pins[0];
    assert_eq!(pin.position, [2.5, 0.0]);
    assert_eq!(pin.orientation, PinOrientation::Right);
}

#[test]
fn flip_with_nothing_selected_records_nothing() {
    let mut editor = editor_with_selected_pin();
    editor.gui.selected = None;
    from_menu(&mut editor, SymbolEditorMsg::FlipSelected);
    assert!(!editor.draft.history.can_undo());
    assert!(!editor.is_dirty());
}
