//! What the held documents mean for their files: unsaved, due a copy, owner
//! of a path, in the way of a folder rename, and dropped when unreadable.

use std::path::{Path, PathBuf};

use signex_engine::pcb::BoardEngine;

use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{DocumentState, Signex, SymbolDocument, TabInfo, TabKind};

fn state() -> DocumentState {
    Signex::new().0.document_state
}

fn with_sheet(path: &Path) -> DocumentState {
    let mut docs = state();
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    docs.insert_engine(path.to_path_buf(), engine);
    docs
}

fn with_board(path: &Path) -> DocumentState {
    let mut docs = state();
    let engine = BoardEngine::new(empty_board(), 1);
    docs.push_pcb_tab("b".into(), path.to_path_buf(), None, engine)
        .expect("the board tab");
    docs
}

fn with_symbol(path: &Path) -> DocumentState {
    let mut docs = state();
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("S"));
    let editor = SymbolDocument::new(path.to_path_buf(), file);
    docs.symbol_editors.insert(path.to_path_buf(), editor);
    docs
}

/// The project `/w/foo/ProjectA.snxprj`, loaded.
fn with_project() -> (DocumentState, PathBuf) {
    let docs = app_workspace("/w/foo", &[]).document_state;
    let path = docs.projects[0].path.clone();
    (docs, path)
}

fn sheet_tab(path: &Path) -> TabInfo {
    TabInfo {
        title: "s".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::Schematic,
    }
}

#[test]
fn a_sheet_wins_over_its_file_only_while_it_is_held_and_unsaved() {
    let path = Path::new("/w/a.snxsch");
    let mut docs = with_sheet(path);
    assert!(!docs.holds_unsaved_sheet(path), "clean: the file is read");
    docs.mark_document_dirty(path);
    assert!(docs.holds_unsaved_sheet(path));
    docs.remove_engine(path);
    assert!(!docs.holds_unsaved_sheet(path), "no engine is held");
}

#[test]
fn a_board_is_due_a_copy_while_it_is_changed_or_being_saved() {
    let path = Path::new("/w/b.snxpcb");
    let mut docs = with_board(path);
    assert!(docs.unsaved_board_paths().is_empty());

    docs.mark_document_dirty(path);
    assert_eq!(docs.unsaved_board_paths(), [path.to_path_buf()]);

    docs.mark_document_clean(path);
    let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());
    assert!(docs.is_board_unsaved(path), "the write has not landed");
    assert!(!docs.is_board_unsaved(Path::new("/w/other.snxpcb")));
}

#[test]
fn a_changed_project_is_due_a_copy_but_not_one_opened_read_only() {
    let (mut docs, path) = with_project();
    assert!(docs.projects_due_a_copy().is_empty());

    docs.mark_document_dirty(&path);
    assert!(docs.is_project_unsaved(&path));
    assert_eq!(docs.projects_due_a_copy(), std::slice::from_ref(&path));

    docs.projects[0].data.unknown.newer_minor_source = Some("snxprj/1.99".into());
    assert!(docs.is_project_unsaved(&path));
    assert!(docs.projects_due_a_copy().is_empty(), "it has no encoding");
}

#[test]
fn a_primitive_is_unsaved_while_its_draft_is_changed_or_being_saved() {
    let path = Path::new("/w/s.snxsym");
    let mut docs = with_symbol(path);
    assert!(!docs.is_primitive_unsaved(path));
    docs.mark_document_dirty(path);
    assert!(docs.is_primitive_unsaved(path));

    docs.mark_document_clean(path);
    let _writing = docs.document_saves.begin(path.to_path_buf(), Vec::new());
    assert!(docs.is_primitive_unsaved(path), "the write has not landed");

    docs.symbol_editors.remove(path);
    assert!(!docs.is_primitive_unsaved(path), "no draft is held");
}

#[test]
fn a_path_is_owned_by_a_tab_a_board_or_an_unsaved_sheet() {
    let sheet = Path::new("/w/a.snxsch");
    let mut docs = with_sheet(sheet);
    assert!(!docs.is_path_owned(sheet), "a clean engine owns nothing");
    docs.mark_document_dirty(sheet);
    assert!(docs.is_path_owned(sheet));

    docs.mark_document_clean(sheet);
    docs.tabs.push(sheet_tab(sheet));
    assert!(docs.is_path_owned(sheet));

    let board = Path::new("/w/b.snxpcb");
    let engine = BoardEngine::new(empty_board(), 1);
    docs.park_pcb_board(board.to_path_buf(), engine);
    assert!(docs.is_path_owned(board), "a parked board");
}

#[test]
fn a_rename_finds_the_first_document_held_at_the_new_folder() {
    let (mut docs, _) = with_project();
    let id = docs.projects[0].id;
    let (from, to) = (Path::new("/w/foo"), Path::new("/w/bar"));
    docs.tabs.push(sheet_tab(Path::new("/w/foo/main.snxsch")));
    docs.tabs.push(sheet_tab(Path::new("/w/bar/z.snxsch")));
    docs.mark_document_dirty(Path::new("/w/bar/a.snxsch"));
    let held = |docs: &DocumentState, to: &Path, is_held: bool| {
        docs.document_held_at_new_folder(id, from, to, |_| is_held)
    };

    let first = Some(PathBuf::from("/w/bar/a.snxsch"));
    assert_eq!(held(&docs, to, true), first, "no tab, but unsaved edits");
    assert_eq!(held(&docs, to, false), None, "no kind holds it");
    assert_eq!(held(&docs, Path::new("/w/baz"), true), None);
    // The project's own documents lie under both names.
    assert_eq!(held(&docs, from, true), None);
}

#[test]
fn a_document_whose_file_cannot_be_read_leaves_nothing_to_save() {
    let sheet = Path::new("/w/a.snxsch");
    let mut docs = with_sheet(sheet);
    docs.mark_document_dirty(sheet);
    docs.drop_unread_sheet(sheet);
    assert!(!docs.engines.contains_key(sheet));
    assert!(!docs.is_document_dirty(sheet));

    let board = Path::new("/w/b.snxpcb");
    let mut docs = with_board(board);
    docs.mark_document_dirty(board);
    docs.drop_unread_board(0, board);
    assert!(docs.pcb_board(board).is_none());
    assert!(!docs.is_document_dirty(board));

    let symbol = Path::new("/w/s.snxsym");
    let mut docs = with_symbol(symbol);
    docs.mark_document_dirty(symbol);
    docs.drop_unread_primitive(symbol);
    assert!(docs.symbol_editors.is_empty());
    assert!(!docs.is_document_dirty(symbol));
}
