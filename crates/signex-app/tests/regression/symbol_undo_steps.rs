//! #760 follow-up — with whole-container symbol snapshots, every edit that
//! reaches a symbol editor must record exactly one undo step. A missed
//! edit is silently reverted by the next unrelated Undo, and the next
//! recorded edit then clears its redo.

use signex_app::app::{
    EditMsg, LocalColorSlot, Message, Signex, SymbolDocument, SymbolViewRequest, TabInfo, TabKind,
};
use signex_app::dock::DockMessage;
use signex_app::library::messages::{LibraryMessage, PrimitiveEdit, SymbolEditorMsg};
use signex_app::panels::{GraphicFieldId, PanelMsg};
use signex_library::{PinDirection, Symbol, SymbolFile};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn symbol_app() -> (Signex, PathBuf) {
    let (mut app, _t) = Signex::new();
    let path = PathBuf::from("lib.snxsym");
    let mut file = SymbolFile::from_symbol(Symbol::empty("A"));
    file.symbols.push(Symbol::empty("B"));
    app.document_state
        .symbol_editors
        .insert(path.clone(), SymbolDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "lib".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = 0;
    (app, path)
}

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn canvas(app: &mut Signex, path: &Path, msg: SymbolEditorMsg) {
    let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Symbol(msg),
    }));
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

fn editor<'a>(app: &'a Signex, path: &Path) -> &'a SymbolDocument {
    &app.document_state.symbol_editors[path]
}

fn summary(app: &Signex, path: &Path) -> Vec<(String, usize)> {
    editor(app, path)
        .draft
        .file
        .symbols
        .iter()
        .map(|s| (s.name.clone(), s.pins.len()))
        .collect()
}

/// #4401: the Font row sets the body text's family in one undo step, and
/// Default clears it.
#[test]
fn a_body_text_font_pick_is_one_undo_step() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddText { x: 0.0, y: 0.0 });
    let idx = editor(&app, &path).draft.file.symbols[0].graphics.len() - 1;
    let family = |app: &Signex| match &editor(app, &path).draft.file.symbols[0].graphics[idx].kind {
        signex_library::SymbolGraphicKind::Text { font_family, .. } => font_family.clone(),
        other => panic!("expected text, got {other:?}"),
    };
    let pick = |app: &mut Signex, family: Option<&str>| {
        let family = family.map(str::to_owned);
        panel(app, PanelMsg::SymEditorSetGraphicFont(idx, family));
    };

    pick(&mut app, Some("Roboto"));
    assert_eq!(family(&app).as_deref(), Some("Roboto"));
    pick(&mut app, None);
    assert_eq!(family(&app), None);

    undo(&mut app);
    assert_eq!(family(&app).as_deref(), Some("Roboto"));
    undo(&mut app);
    assert_eq!(family(&app), None, "the second undo takes back the pick");
    assert_eq!(
        editor(&app, &path).draft.file.symbols[0].graphics.len(),
        idx + 1,
        "and keeps the text"
    );
}

#[test]
fn add_symbol_is_its_own_undo_step() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    panel(&mut app, PanelMsg::SchLibraryAddSymbol);
    assert_eq!(summary(&app, &path).len(), 3);

    undo(&mut app);

    assert_eq!(
        summary(&app, &path),
        [("A".into(), 1), ("B".into(), 0)],
        "undo removes the new symbol and keeps A's pin"
    );
}

#[test]
fn symbol_rename_undoes_alone() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    panel(&mut app, PanelMsg::SymEditorSetSymbolName("Renamed".into()));
    assert_eq!(summary(&app, &path)[0], ("Renamed".into(), 1));

    undo(&mut app);

    assert_eq!(
        summary(&app, &path)[0],
        ("A".into(), 1),
        "undo restores the old name and keeps the pin"
    );
}

#[test]
fn typing_in_one_field_is_one_undo_step() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    let original_pin_name = editor(&app, &path).draft.file.symbols[0].pins[0]
        .name
        .clone();
    for text in ["R", "Re", "Res"] {
        panel(&mut app, PanelMsg::SymEditorSetSymbolName(text.into()));
    }
    for text in ["1", "12"] {
        panel(
            &mut app,
            PanelMsg::SymEditorSetPinName {
                pin_idx: 0,
                value: text.into(),
            },
        );
    }

    undo(&mut app);
    assert_eq!(
        editor(&app, &path).draft.file.symbols[0].pins[0].name,
        original_pin_name,
        "one undo reverts the whole pin-name burst"
    );
    assert_eq!(editor(&app, &path).draft.file.symbols[0].name, "Res");
    undo(&mut app);
    assert_eq!(
        editor(&app, &path).draft.file.symbols[0].name,
        "A",
        "one undo reverts the whole rename burst"
    );
    assert_eq!(editor(&app, &path).draft.file.symbols[0].pins.len(), 1);
}

#[test]
fn every_properties_edit_records_exactly_one_step() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    canvas(
        &mut app,
        &path,
        SymbolEditorMsg::AddRectangle {
            from_x: 0.0,
            from_y: 0.0,
            to_x: 2.0,
            to_y: 2.0,
        },
    );
    let edits: Vec<(&str, PanelMsg)> = vec![
        (
            "pin electrical",
            PanelMsg::SymEditorSetPinElectrical {
                pin_idx: 0,
                value: PinDirection::Output,
            },
        ),
        (
            "pin x",
            PanelMsg::SymEditorSetPinX {
                pin_idx: 0,
                value: 5.08,
            },
        ),
        (
            "pin y",
            PanelMsg::SymEditorSetPinY {
                pin_idx: 0,
                value: 5.08,
            },
        ),
        (
            "pin length",
            PanelMsg::SymEditorSetPinLength {
                pin_idx: 0,
                value: 3.0,
            },
        ),
        (
            "pin number",
            PanelMsg::SymEditorSetPinNumber {
                pin_idx: 0,
                value: "9".into(),
            },
        ),
        (
            "pin description",
            PanelMsg::SymEditorSetPinDescription {
                pin_idx: 0,
                value: "d".into(),
            },
        ),
        ("pin hidden", PanelMsg::SymEditorTogglePinHidden(0)),
        (
            "symbol designator",
            PanelMsg::SymEditorSetSymbolDesignator("U9?".into()),
        ),
        ("symbol mirrored", PanelMsg::SymEditorToggleSymbolMirrored),
        (
            "graphic stroke",
            PanelMsg::SymEditorSetGraphicField {
                idx: 0,
                field: GraphicFieldId::StrokeWidth,
                value: 0.3,
            },
        ),
        (
            "graphic fill",
            PanelMsg::SymEditorSetGraphicFill {
                idx: 0,
                color: [1, 2, 3, 255],
            },
        ),
        (
            "local colour",
            PanelMsg::SymEditorSetLocalColor {
                slot: LocalColorSlot::Fill,
                color: [1, 2, 3, 255],
            },
        ),
    ];
    for (label, msg) in edits {
        let before = editor(&app, &path).draft.history.undo_len();
        panel(&mut app, msg);
        assert_eq!(
            editor(&app, &path).draft.history.undo_len(),
            before + 1,
            "{label} must record exactly one undo step"
        );
    }
}

#[test]
fn undo_that_switches_symbol_resets_part_and_viewport() {
    let (mut app, path) = symbol_app();
    {
        let ed = app.document_state.symbol_editors.get_mut(&path).unwrap();
        ed.draft.file.symbols[0].part_count = 3;
        ed.draft.file.symbols[1].part_count = 3;
        let snap = ed.snapshot();
        ed.commit_history(snap);
        ed.draft.active_idx = 1;
        ed.draft.active_part = 3;
        ed.gui.pending_view = None;
        ed.gui.cursor_mm = Some((9.0, 9.0));
    }
    undo(&mut app);

    let ed = editor(&app, &path);
    assert_eq!(ed.draft.active_idx, 0);
    assert_eq!(ed.draft.active_part, 1, "switching symbol starts on unit 1");
    assert_eq!(ed.gui.pending_view, Some(SymbolViewRequest::CenterOrigin));
    assert_eq!(ed.gui.cursor_mm, None);
}

#[test]
fn undo_after_save_keeps_the_quit_gate_armed() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    // What a save does: the snapshot's depth becomes the save point, the
    // editor flag clears, and the workspace marker clears when it lands.
    app.document_state
        .symbol_editors
        .get_mut(&path)
        .unwrap()
        .mark_saved();
    app.document_state.mark_document_clean(&path);

    undo(&mut app);

    assert!(
        app.document_state.is_document_dirty(&path),
        "undo re-dirties the document, so the quit gate must see it"
    );
}

/// #1854: undoing the only edit since open is the file again; redo is not.
#[test]
fn undo_back_to_the_opened_state_reads_clean_everywhere() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    assert!(app.document_state.is_document_dirty(&path));

    undo(&mut app);
    assert!(
        !app.document_state.is_document_dirty(&path),
        "the draft equals its file again"
    );
}

/// #1854: the canvas Ctrl+Z path (`SymbolEditorMsg::Undo`) reads clean too.
#[test]
fn canvas_undo_back_to_the_opened_state_reads_clean() {
    let (mut app, path) = symbol_app();
    canvas(&mut app, &path, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
    canvas(&mut app, &path, SymbolEditorMsg::Undo);
    assert!(!app.document_state.is_document_dirty(&path));
    canvas(&mut app, &path, SymbolEditorMsg::Redo);
    assert!(app.document_state.is_document_dirty(&path));
}

#[test]
fn history_shares_unchanged_symbols_between_snapshots() {
    let mut file = SymbolFile::from_symbol(Symbol::empty("A"));
    file.symbols.push(Symbol::empty("B"));
    file.symbols.push(Symbol::empty("C"));
    let mut ed = SymbolDocument::new(PathBuf::from("t.snxsym"), file);
    let first = ed.snapshot();
    ed.commit_history(first);
    ed.draft.file.symbols[1].name = "B2".into();
    let second = ed.snapshot();

    let first = &ed.draft.history.undo_steps()[0];
    assert!(Arc::ptr_eq(&first.symbols[0], &second.symbols[0]));
    assert!(!Arc::ptr_eq(&first.symbols[1], &second.symbols[1]));
    assert!(Arc::ptr_eq(&first.symbols[2], &second.symbols[2]));
}
