//! #3197: the parts of the symbol disk-conflict flow only the crate can see:
//! the blocking save's refusal and the fresh history a Reload leaves.

use std::path::{Path, PathBuf};

use crate::app::{FileMsg, Message, OverlayMsg, Signex};
use crate::library::messages::SymbolEditorMsg;
use crate::task_driver::TaskDriver;
use signex_library::{Symbol, SymbolFile};

/// A two-symbol file open in a symbol editor tab, whose first symbol the
/// editor gave a pin (one undo step) and another program changed on disk.
/// Returns the app, the path and the bytes the other program left.
fn conflicted(dir: &Path) -> (Signex, PathBuf, Vec<u8>) {
    let path = dir.join("pair.snxsym");
    let mut file = SymbolFile::from_symbol(Symbol::empty("Amp3197"));
    file.symbols.push(Symbol::empty("Buf3197"));
    std::fs::write(&path, file.to_toml_string().unwrap()).unwrap();
    let (mut app, _boot) = Signex::new();
    app.open_symbol_editor_tab(path.clone(), file.clone());

    let mut theirs = file;
    theirs.symbols[0].description = "written by another program".into();
    std::fs::write(&path, theirs.to_toml_string().unwrap()).unwrap();
    let editor = app.document_state.symbol_editors.get_mut(&path).unwrap();
    crate::library::editor::symbol::apply_symbol_primitive_edit(
        editor,
        SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 },
    );
    editor.mark_dirty();
    app.document_state.mark_document_dirty(&path);
    let bytes = std::fs::read(&path).unwrap();
    (app, path, bytes)
}

#[test]
fn the_blocking_save_is_refused_naming_the_symbol_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, theirs) = conflicted(dir.path());

    let refused = app.save_primitive_tab_blocking(&path).unwrap_err();

    assert!(
        format!("{refused:#}").contains("Amp3197 in pair.snxsym changed on disk"),
        "{refused:#}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), theirs);
    assert!(app.document_state.is_document_dirty(&path));
}

/// Reload from disk installs a new editor, as the sheet card's Reload
/// installs a new engine: the undo history starts empty.
#[test]
fn reload_from_the_card_leaves_a_fresh_history() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, theirs) = conflicted(dir.path());
    assert!(
        app.document_state.symbol_editors[&path]
            .draft
            .history
            .can_undo()
    );

    TaskDriver::new()
        .send(&mut app, Message::File(FileMsg::Save))
        .unwrap();
    assert!(app.document_view.error_notice.is_some(), "the card asks");
    TaskDriver::new()
        .send(
            &mut app,
            Message::Overlay(OverlayMsg::DiskConflictReloadChosen),
        )
        .unwrap();

    let editor = &app.document_state.symbol_editors[&path];
    assert!(!editor.draft.history.can_undo(), "a fresh history");
    assert_eq!(
        editor.draft.file.symbols[0].description,
        "written by another program"
    );
    assert!(editor.draft.file.symbols[0].pins.is_empty());
    assert!(!app.document_state.is_document_dirty(&path));
    assert_eq!(std::fs::read(&path).unwrap(), theirs);
}
