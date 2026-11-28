//! #3207: symbol editor Undo and Redo bring back the selection that was
//! current when the step was recorded, as the footprint editor does. The
//! record lives in the GUI view, keyed by the item's content, not its slot.

use std::path::PathBuf;
use std::sync::Arc;

use signex_library::{Symbol, SymbolFile, SymbolGraphic, SymbolGraphicKind, SymbolPin};

use super::SymbolDocument;
use crate::library::editor::symbol::SymbolSelection;
use crate::library::editor::symbol::state::FieldKey;
use crate::library::editor::symbol::updates::apply_symbol_primitive_edit;
use crate::library::messages::SymbolEditorMsg;

fn pin(number: &str, x: f64) -> SymbolPin {
    let mut pin = SymbolPin::new(number, format!("P{number}"));
    pin.position = [x, 0.0];
    pin
}

fn line(y: f64) -> SymbolGraphic {
    SymbolGraphic {
        kind: SymbolGraphicKind::Line {
            from: [0.0, y],
            to: [5.0, y],
        },
        stroke_width: 0.15,
        fill: None,
        unfilled: false,
        part_number: 0,
        body_style: 1,
    }
}

/// Three pins `1`..`3` and two lines.
fn editor() -> SymbolDocument {
    let mut symbol = Symbol::empty("Sym");
    symbol.pins = vec![pin("1", 0.0), pin("2", 2.54), pin("3", 5.08)];
    symbol.graphics = vec![line(1.0), line(2.0)];
    SymbolDocument::new(PathBuf::from("Lib.snxsym"), SymbolFile::from_symbol(symbol))
}

fn edit(editor: &mut SymbolDocument, msg: SymbolEditorMsg) {
    apply_symbol_primitive_edit(editor, msg);
}

fn select(editor: &mut SymbolDocument, selection: Option<SymbolSelection>) {
    editor.gui.selected = selection;
}

fn drag(editor: &mut SymbolDocument, x: f64, y: f64) {
    edit(editor, SymbolEditorMsg::MoveSelected { x, y });
    edit(editor, SymbolEditorMsg::DragCommit);
}

#[test]
fn undo_and_redo_of_a_move_restore_the_selection_of_each_side() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(1)));
    let start = editor.primitive().pins[1].position;
    drag(&mut editor, 10.16, 10.16);
    let moved = editor.primitive().pins[1].position;
    assert_ne!(moved, start, "the drag moved the pin");
    select(&mut editor, Some(SymbolSelection::Graphic(0)));

    assert!(editor.undo());
    assert_eq!(editor.primitive().pins[1].position, start);
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Pin(1)));

    select(&mut editor, None);
    assert!(editor.redo());
    assert_eq!(editor.primitive().pins[1].position, moved);
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Graphic(0)),
        "redo shows the selection current when Undo recorded the step"
    );
}

#[test]
fn undo_and_redo_of_an_add_restore_the_graphic_then_the_new_pin() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Graphic(1)));
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Pin(3)));

    assert!(editor.undo());
    assert_eq!(editor.primitive().pins.len(), 3);
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Graphic(1)));

    assert!(editor.redo());
    assert_eq!(editor.primitive().pins.len(), 4);
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Pin(3)));
}

#[test]
fn undo_of_a_delete_selects_the_pin_it_brings_back() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(1)));
    edit(&mut editor, SymbolEditorMsg::DeleteSelected);
    assert_eq!(editor.primitive().pins.len(), 2);
    assert_eq!(editor.gui.selected, None, "the delete cleared it");

    assert!(editor.undo());
    assert_eq!(editor.primitive().pins[1].number, "2");
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Pin(1)));

    assert!(editor.redo());
    assert_eq!(editor.primitive().pins.len(), 2);
    assert_eq!(editor.gui.selected, None, "nothing was selected after it");
}

#[test]
fn undo_and_redo_of_a_property_edit_restore_the_edited_pin_selection() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(2)));
    edit(
        &mut editor,
        SymbolEditorMsg::SetPinName {
            idx: 2,
            name: "CLK".into(),
        },
    );
    assert_eq!(editor.primitive().pins[2].name, "CLK");
    select(&mut editor, Some(SymbolSelection::Field(FieldKey::Value)));

    assert!(editor.undo());
    assert_eq!(editor.primitive().pins[2].name, "P3");
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Pin(2)),
        "found by the content it had before the edit"
    );

    assert!(editor.redo());
    assert_eq!(editor.primitive().pins[2].name, "CLK");
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Field(FieldKey::Value)),
        "the field was selected when Undo recorded the step"
    );
}

#[test]
fn a_field_and_the_whole_symbol_are_restored_too() {
    for selection in [
        SymbolSelection::Field(FieldKey::Reference),
        SymbolSelection::All,
    ] {
        let mut editor = editor();
        select(&mut editor, Some(selection.clone()));
        edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });

        assert!(editor.undo());
        assert_eq!(editor.gui.selected, Some(selection));
    }
}

#[test]
fn undo_of_a_group_move_restores_the_pins_and_graphics_selected() {
    let mut editor = editor();
    let group = SymbolSelection::Multiple {
        pin_indices: vec![0, 2],
        graphic_indices: vec![1],
    };
    select(&mut editor, Some(group.clone()));
    edit(&mut editor, SymbolEditorMsg::MoveAll { dx: 2.54, dy: 0.0 });
    edit(&mut editor, SymbolEditorMsg::DragCommit);
    select(&mut editor, Some(SymbolSelection::Graphic(0)));

    assert!(editor.undo());
    assert_eq!(editor.primitive().pins[0].position, [0.0, 0.0]);
    assert_eq!(editor.gui.selected, Some(group));

    assert!(editor.redo());
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Graphic(0)));
}

#[test]
fn undo_of_a_graphic_move_restores_the_graphic_selection() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Graphic(0)));
    let start = editor.primitive().graphics[0].clone();
    drag(&mut editor, 2.54, 7.62);
    assert_ne!(editor.primitive().graphics[0], start, "the drag moved it");
    select(&mut editor, None);

    assert!(editor.undo());
    assert_eq!(editor.primitive().graphics[0], start);
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Graphic(0)));
}

/// Replace the active symbol of the newest undo step, as if the step had
/// been recorded with that content.
fn rewrite_newest_undo_step(editor: &mut SymbolDocument, change: impl FnOnce(&mut Symbol)) {
    let step = editor
        .draft
        .history
        .undo_steps_mut()
        .last_mut()
        .expect("a step");
    let idx = step.active_idx;
    change(Arc::make_mut(&mut step.symbols[idx]));
}

#[test]
fn a_recorded_item_that_no_longer_exists_is_dropped_from_the_selection() {
    let mut editor = editor();
    select(
        &mut editor,
        Some(SymbolSelection::Multiple {
            pin_indices: vec![0, 1],
            graphic_indices: vec![1],
        }),
    );
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    rewrite_newest_undo_step(&mut editor, |symbol| {
        symbol.pins.remove(1);
        symbol.graphics.clear();
    });

    assert!(editor.undo());
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Multiple {
            pin_indices: vec![0],
            graphic_indices: vec![],
        }),
        "pin 2 and the line are gone; pin 1 stays selected"
    );
}

#[test]
fn a_single_recorded_item_that_is_gone_leaves_nothing_selected() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(2)));
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    rewrite_newest_undo_step(&mut editor, |symbol| {
        symbol.pins.truncate(2);
    });

    assert!(editor.undo());
    assert_eq!(editor.gui.selected, None);
}

#[test]
fn a_recorded_item_whose_slot_shifted_is_found_by_its_content() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(2)));
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    rewrite_newest_undo_step(&mut editor, |symbol| {
        symbol.pins.remove(0);
    });

    assert!(editor.undo());
    assert_eq!(editor.primitive().pins[1].number, "3");
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Pin(1)),
        "pin 3, not whatever sits in slot 2"
    );
}

#[test]
fn undo_past_the_first_step_keeps_the_restored_selection() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(0)));
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    assert!(editor.undo());
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Pin(0)));

    assert!(!editor.undo(), "nothing left to undo");
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Pin(0)));
}

#[test]
fn a_new_edit_after_undo_drops_the_redo_record_with_its_step() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(0)));
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    assert!(editor.undo());
    select(&mut editor, Some(SymbolSelection::Graphic(1)));
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 0.0, y: 7.62 });
    select(&mut editor, None);

    assert!(!editor.redo(), "the new edit cut the redo branch");
    assert!(editor.undo());
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Graphic(1)),
        "the new edit's own record, not the cut step's"
    );
}

#[test]
fn a_draft_step_recorded_without_a_record_restores_no_selection() {
    let mut editor = editor();
    select(&mut editor, Some(SymbolSelection::Pin(0)));
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    // A step the GUI never saw, on top of the recorded one.
    let snap = editor.snapshot();
    editor.draft.commit_history(snap);
    select(&mut editor, Some(SymbolSelection::Graphic(0)));

    assert!(editor.undo());
    assert_eq!(editor.gui.selected, None, "the unseen step has no record");
    assert!(editor.undo());
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Pin(0)),
        "the older record stays paired with its own step"
    );
}

#[test]
fn undo_onto_another_symbol_restores_that_symbols_selection() {
    let mut editor = editor();
    editor.draft.file.symbols.push(Symbol::empty("Other"));
    select(&mut editor, Some(SymbolSelection::Pin(1)));
    let snap = editor.snapshot();
    editor.commit_history(snap);
    editor.draft.active_idx = 1;
    editor.reset_view_for_symbol_switch();

    assert!(editor.undo());
    assert_eq!(editor.draft.active_idx, 0);
    assert_eq!(editor.gui.selected, Some(SymbolSelection::Pin(1)));
}

#[test]
fn of_two_identical_recorded_items_each_takes_the_first_free_match() {
    let mut editor = editor();
    editor.primitive_mut().pins = vec![pin("1", 0.0), pin("1", 0.0)];
    select(
        &mut editor,
        Some(SymbolSelection::Multiple {
            pin_indices: vec![0, 1],
            graphic_indices: vec![],
        }),
    );
    edit(&mut editor, SymbolEditorMsg::AddPin { x: 7.62, y: 0.0 });
    rewrite_newest_undo_step(&mut editor, |symbol| {
        symbol.pins.insert(0, pin("9", 5.08));
    });

    assert!(editor.undo());
    assert_eq!(
        editor.gui.selected,
        Some(SymbolSelection::Multiple {
            pin_indices: vec![1, 2],
            graphic_indices: vec![],
        }),
        "both copies stay selected, none twice"
    );
}
