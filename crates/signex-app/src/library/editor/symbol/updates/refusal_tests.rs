//! #3129: pin text a save could not store is refused where it is entered,
//! and a file that opened repaired takes no edit until it is saved.

use std::path::PathBuf;

use signex_library::{Symbol, SymbolFile, SymbolPin, UnstorablePinText};

use super::*;
use crate::app::{Message, Signex, SymbolDocument, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::PanelMsg;

fn editor_with_pin() -> SymEditor {
    let mut symbol = Symbol::empty("OPAMP");
    symbol.pins.push(SymbolPin::new("7", "OUT"));
    SymEditor::new(PathBuf::from("t.snxsym"), SymbolFile::from_symbol(symbol))
}

fn status(editor: &SymEditor) -> String {
    crate::library::editor::symbol::status::segment(editor, signex_i18n::I18n::en_us_ref())
        .text
        .replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn a_canvas_pin_rename_with_cr_nul_del_or_a_mix_is_refused_and_says_why() {
    for (name, character, code) in [
        ("A\rB", '\r', "U+000D"),
        ("A\0B", '\0', "U+0000"),
        ("A\u{7f}B", '\u{7f}', "U+007F"),
        ("A\u{1}B\rC", '\u{1}', "U+0001"),
    ] {
        let mut editor = editor_with_pin();
        apply_symbol_primitive_edit(
            &mut editor,
            SymbolEditorMsg::SetPinName {
                idx: 0,
                name: name.into(),
            },
        );
        assert_eq!(editor.primitive().pins[0].name, "OUT", "{name:?} refused");
        assert!(!editor.is_dirty(), "{name:?}: no edit");
        assert!(!editor.undo(), "{name:?}: no undo step");
        assert_eq!(
            editor.gui.pin_text_refusal,
            Some(UnstorablePinText {
                pin_index: 0,
                column: "name",
                character,
            })
        );
        let line = status(&editor);
        for part in ["name", "pin 7", code] {
            assert!(line.contains(part), "{part} missing from {line}");
        }
    }
}

#[test]
fn a_pin_already_holding_unstorable_text_does_not_excuse_new_text_on_another() {
    let mut editor = editor_with_pin();
    editor.primitive_mut().pins[0].name = "A\rB".into();
    editor.primitive_mut().pins.push(SymbolPin::new("8", "IN"));

    apply_symbol_primitive_edit(
        &mut editor,
        SymbolEditorMsg::SetPinName {
            idx: 1,
            name: "C\rD".into(),
        },
    );

    assert_eq!(
        editor.primitive().pins[1].name,
        "IN",
        "new bad text refused"
    );
    assert_eq!(
        editor.gui.pin_text_refusal,
        Some(UnstorablePinText {
            pin_index: 1,
            column: "name",
            character: '\r',
        })
    );
}

#[test]
fn deleting_a_clean_pin_above_a_pin_with_held_bad_text_is_not_refused() {
    let mut before = Symbol::empty("OPAMP");
    before.pins.push(SymbolPin::new("1", "A"));
    before.pins.push(SymbolPin::new("2", "B"));
    before.pins.push(SymbolPin::new("3", "A\rB"));
    let mut after = before.clone();
    after.pins.remove(0);

    assert_eq!(new_unstorable_pin_text(&before, &after), None);
}

#[test]
fn bad_text_copied_onto_another_pin_is_new_even_when_a_pin_holds_the_same() {
    let mut before = Symbol::empty("OPAMP");
    before.pins.push(SymbolPin::new("1", "A\rB"));
    before.pins.push(SymbolPin::new("2", "B"));
    let mut after = before.clone();
    after.pins[1].name = "A\rB".into();

    assert_eq!(
        new_unstorable_pin_text(&before, &after),
        Some(UnstorablePinText {
            pin_index: 1,
            column: "name",
            character: '\r',
        })
    );
}

#[test]
fn a_clean_rename_after_a_refusal_applies_and_clears_it() {
    let mut editor = editor_with_pin();
    let rename = |name: &str| SymbolEditorMsg::SetPinNumber {
        idx: 0,
        number: name.into(),
    };
    apply_symbol_primitive_edit(&mut editor, rename("8\r"));
    assert!(editor.gui.pin_text_refusal.is_some());
    apply_symbol_primitive_edit(&mut editor, rename("8"));
    assert_eq!(editor.primitive().pins[0].number, "8");
    assert!(editor.is_dirty());
    assert_eq!(editor.gui.pin_text_refusal, None);
}

/// #4424: the pin's Designator field takes a pad list as written; it is no
/// unstorable text, it is one undo step, and the file then saves as v7.
#[test]
fn a_designator_listing_several_pads_applies_as_written() {
    let mut editor = editor_with_pin();
    apply_symbol_primitive_edit(
        &mut editor,
        SymbolEditorMsg::SetPinNumber {
            idx: 0,
            number: "7, 14".into(),
        },
    );
    assert_eq!(editor.gui.pin_text_refusal, None);
    assert_eq!(editor.primitive().pins[0].number, "7, 14");
    assert!(editor.is_dirty());
    let file = SymbolFile::from_symbol(editor.primitive().clone());
    let text = file.to_toml_string().expect("save");
    assert!(text.contains("format = \"snxsym/v7\""), "{text}");
    assert!(editor.undo(), "one undo step");
    assert_eq!(editor.primitive().pins[0].number, "7");
}

#[test]
fn a_repaired_draft_refuses_edits_but_still_pans_until_saved() {
    let mut editor = editor_with_pin();
    editor.draft.open_repaired(SymbolDocument::HISTORY_DEPTH);
    assert!(editor.is_dirty(), "the repair is not on disk");
    let camera = editor.gui.camera.offset;
    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    assert_eq!(editor.primitive().pins.len(), 1, "no pin added");
    assert_eq!(editor.gui.selected, None);
    assert!(status(&editor).contains("Save it"), "{}", status(&editor));
    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::Pan { dx: 5.0, dy: 0.0 });
    assert_ne!(editor.gui.camera.offset, camera, "the view still moves");

    // A save taking its snapshot is not yet the repair on disk.
    editor.mark_saved();
    assert!(
        editor.draft.is_read_only(),
        "read-only until the write lands"
    );
    editor.draft.repair_written();
    apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    assert_eq!(editor.primitive().pins.len(), 2, "editable once saved");
}

#[test]
fn a_repaired_draft_refuses_an_edit_carried_by_a_menu_action_or_a_measurement() {
    let add_pin = || Box::new(SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    for msg in [
        SymbolEditorMsg::ContextMenuAction(add_pin()),
        SymbolEditorMsg::ViewportMeasured {
            width: 400.0,
            height: 300.0,
            then: Some(add_pin()),
        },
    ] {
        let mut editor = editor_with_pin();
        editor.draft.open_repaired(SymbolDocument::HISTORY_DEPTH);
        apply_symbol_primitive_edit(&mut editor, msg);
        assert_eq!(editor.primitive().pins.len(), 1, "no pin added");
        assert!(editor.gui.read_only_refused, "the refusal is shown");
    }
}

#[test]
fn a_repaired_draft_still_selects_and_reads_the_cursor() {
    let mut editor = editor_with_pin();
    editor.draft.open_repaired(SymbolDocument::HISTORY_DEPTH);
    let select = SymbolEditorMsg::Select(crate::library::messages::SymbolSelectionMsg::Pin(0));
    apply_symbol_primitive_edit(&mut editor, select);
    assert!(editor.gui.selected.is_some(), "selection is not an edit");
    let cursor = SymbolEditorMsg::CursorAt {
        x_mm: Some(1.0),
        y_mm: Some(2.0),
    };
    apply_symbol_primitive_edit(&mut editor, cursor);
    assert_eq!(editor.gui.cursor_mm, Some((1.0, 2.0)));
    assert!(!editor.gui.read_only_refused);
}

/// The pointer-move messages run on a read-only draft without a copy of it.
#[test]
fn view_messages_are_not_document_changes() {
    use super::refusals::can_change_document;
    let view = [
        SymbolEditorMsg::Pan { dx: 1.0, dy: 0.0 },
        SymbolEditorMsg::ZoomFactor {
            sx: 0.0,
            sy: 0.0,
            factor: 1.1,
        },
        SymbolEditorMsg::CursorAt {
            x_mm: None,
            y_mm: None,
        },
        SymbolEditorMsg::Deselect,
    ];
    assert!(view.iter().all(|msg| !can_change_document(msg)));
    let edits = [
        SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 },
        SymbolEditorMsg::DeleteSelected,
        SymbolEditorMsg::Undo,
    ];
    assert!(edits.iter().all(can_change_document));
}

/// The refusal names the field from the catalog, so another language
/// translates it, not the file's column id.
#[test]
fn the_refused_field_is_a_catalog_label() {
    use super::refusals::pin_column_label;
    for column in ["number", "name", "description", "function"] {
        assert!(pin_column_label(column).is_message(), "{column}");
        let refusal = UnstorablePinText {
            pin_index: 0,
            column,
            character: '\r',
        };
        let line = pin_text_refused(&refusal, "7", signex_i18n::I18n::en_us_ref()).into_string();
        assert!(line.contains(column), "{column} missing from {line}");
    }
}

fn app_with_symbol(editor: SymEditor) -> (Signex, PathBuf) {
    let (mut app, _task) = Signex::new();
    let path = editor.path.clone();
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "OPAMP".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
}

fn set_pin_name(app: &mut Signex, value: &str) {
    let msg = PanelMsg::SymEditorSetPinName {
        pin_idx: 0,
        value: value.into(),
    };
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

#[test]
fn a_pasted_pin_name_with_cr_is_refused_in_the_properties_field() {
    let (mut app, path) = app_with_symbol(editor_with_pin());
    set_pin_name(&mut app, "OUT\r");
    let editor = app.document_state.symbol_editors.get(&path).unwrap();
    assert_eq!(editor.primitive().pins[0].name, "OUT");
    assert!(!editor.is_dirty());
    let shown = app
        .document_view
        .panel_ctx
        .symbol_editor
        .as_ref()
        .and_then(|ctx| ctx.pin_text_refusal.clone());
    assert_eq!(
        shown.map(|r| (r.pin_index, r.column, r.character)),
        Some((0, "name", '\r')),
        "the panel shows the refusal under the field"
    );
    set_pin_name(&mut app, "OUTA");
    let editor = app.document_state.symbol_editors.get(&path).unwrap();
    assert_eq!(editor.primitive().pins[0].name, "OUTA");
    assert_eq!(editor.gui.pin_text_refusal, None);
}

#[test]
fn a_repaired_draft_refuses_properties_edits() {
    let mut editor = editor_with_pin();
    editor.draft.open_repaired(SymbolDocument::HISTORY_DEPTH);
    let (mut app, path) = app_with_symbol(editor);
    set_pin_name(&mut app, "IN");
    let editor = app.document_state.symbol_editors.get(&path).unwrap();
    assert_eq!(editor.primitive().pins[0].name, "OUT");
    assert!(status(editor).contains("Save it"), "{}", status(editor));
}
