//! #3076: the document lease hook on library documents. A symbol or
//! footprint editor, a library's tables and rows and a component row's undo
//! are refused while an extension holds the document; Save is never asked.

use std::path::{Path, PathBuf};

use super::*;
use crate::app::document_lease::tests::{HELD_REASON, LeaseBook, hold, holder_host};
use crate::extension::EditKind;

const LIBRARY: &str = "/w/held_lib_3076.snxlib";

/// An app with the holder installed and a symbol editor open as the active
/// tab, one edit made while nothing was held.
fn app_with_edited_symbol() -> (Signex, PathBuf, std::sync::Arc<std::sync::Mutex<LeaseBook>>) {
    let (host, book) = holder_host();
    let (app, _task) = Signex::new();
    let mut app = app.with_extensions(host);
    let path = PathBuf::from(format!("{LIBRARY}/symbols/r.snxsym"));
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("S"));
    app.document_state.symbol_editors.insert(
        path.clone(),
        crate::app::SymbolDocument::new(path.clone(), file),
    );
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "r".into(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    let _ = app.update(symbol_edit(
        &path,
        SymbolEditorMsg::AddPin { x: 1.0, y: 2.0 },
    ));
    assert!(app.document_state.symbol_editors[&path].is_dirty());
    (app, path, book)
}

fn symbol_edit(path: &Path, msg: SymbolEditorMsg) -> crate::app::Message {
    crate::app::Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Symbol(msg),
    })
}

fn symbol_state(app: &Signex, path: &Path) -> String {
    format!("{:?}", app.document_state.symbol_editors[path].snapshot())
}

fn asked(book: &std::sync::Arc<std::sync::Mutex<LeaseBook>>, path: &Path) -> Vec<EditKind> {
    let book = book.lock().expect("the book");
    (book.asked.iter())
        .filter(|(asked, _)| asked == path)
        .map(|(_, kind)| *kind)
        .collect()
}

#[test]
fn a_held_symbol_refuses_an_edit_its_undo_and_the_properties_panel() {
    let (mut app, path, book) = app_with_edited_symbol();
    hold(&book, &path);
    let before = symbol_state(&app, &path);

    let _ = app.update(symbol_edit(
        &path,
        SymbolEditorMsg::AddPin { x: 3.0, y: 4.0 },
    ));
    assert_eq!(symbol_state(&app, &path), before, "the edit is refused");
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
    assert_eq!(symbol_state(&app, &path), before, "Ctrl+Z is refused");
    let _ = app.update(symbol_edit(&path, SymbolEditorMsg::Undo));
    assert_eq!(symbol_state(&app, &path), before, "the editor's Undo too");
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::SymEditorSetSymbolName("Renamed".into()),
    )));
    assert_eq!(symbol_state(&app, &path), before, "the panel is refused");
    let kinds = asked(&book, &path);
    assert!(kinds.contains(&EditKind::Edit) && kinds.contains(&EditKind::Undo));

    // Save is never asked, and is not refused.
    let save = LibraryMessage::PrimitiveEditorEvent {
        path: path.clone(),
        msg: PrimitiveEdit::Save,
    };
    let asked_before = book.lock().expect("the book").asked.len();
    assert!(app.primitive_edit_refusal(&save).is_none());
    assert_eq!(book.lock().expect("the book").asked.len(), asked_before);

    // Let go: the same edit lands.
    book.lock().expect("the book").held.clear();
    let _ = app.update(symbol_edit(
        &path,
        SymbolEditorMsg::AddPin { x: 3.0, y: 4.0 },
    ));
    assert_ne!(symbol_state(&app, &path), before);
}

#[test]
fn a_held_footprint_refuses_an_edit_with_the_reason() {
    let (host, book) = holder_host();
    let (app, _task) = Signex::new();
    let app = app.with_extensions(host);
    let path = PathBuf::from(format!("{LIBRARY}/footprints/f.snxfpt"));
    hold(&book, &path);
    let edit = LibraryMessage::PrimitiveEditorEvent {
        path: path.clone(),
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::AddPad {
            x_mm: 1.0,
            y_mm: 0.0,
        }),
    };
    let refusal = app.primitive_edit_refusal(&edit).expect("refused");
    assert!(refusal.contains(HELD_REASON), "{refusal}");
    let view = LibraryMessage::PrimitiveEditorEvent {
        path: path.clone(),
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SelectAllOnLayer),
    };
    assert!(app.primitive_edit_refusal(&view).is_none(), "view-only");
}

#[test]
fn a_held_library_refuses_table_and_row_writes_and_a_row_undo() {
    let (host, book) = holder_host();
    let (app, _task) = Signex::new();
    let mut app = app.with_extensions(host);
    let library = PathBuf::from(LIBRARY);
    assert!(
        !app.refuse_read_only_write(&library),
        "free: the write goes on"
    );
    hold(&book, &library);
    assert!(app.refuse_read_only_write(&library), "held: refused");
    // A table edit through the dispatcher stops at the same check.
    let _ = app.update(crate::app::Message::Library(
        LibraryMessage::BrowserBeginAddTable {
            library_path: library.clone(),
        },
    ));
    let address = EditorAddress::new(library.clone(), "t".into(), RowId::default());
    assert!(!app.step_component_editor_at(&address, true));
    assert_eq!(
        asked(&book, &library),
        [
            EditKind::Edit,
            EditKind::Edit,
            EditKind::Edit,
            EditKind::Undo
        ]
    );
    // The mount-only check a Save uses never asks.
    assert!(!app.refuse_read_only_mount(&library));
    assert_eq!(asked(&book, &library).len(), 4);
}

/// New Library lists the library in the project file: a held one refuses
/// it, nothing is registered and the project stays clean.
#[test]
fn new_library_on_a_held_project_file_registers_nothing() {
    let app = crate::app::handlers::menu::export::tests::app_workspace("/w/held_project", &[]);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    let project = app.document_state.projects[0].path.clone();
    hold(&book, &project);
    let lib = PathBuf::from("/w/held_project/libs/New.snxlib");
    let _ = app.handle_create_library_at_path(project.clone(), lib, false, false);
    assert!(app.document_state.projects[0].pending_libraries.is_empty());
    assert!(!app.document_state.is_document_dirty(&project));
    assert_eq!(asked(&book, &project), [EditKind::Edit]);
}
