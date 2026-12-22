//! #4043: a symbol or footprint document an extension opens from content is
//! an unwritten editor tab with undo and a revision; its content is
//! replaced only against the revision it was built from; every refused
//! path is named.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};
use signex_types::document_id::DocumentId;

use super::test_writer::{Book, fire, queue, writer_app, writer_id};
use super::{LibraryContent, WriteRefused, open_document_from_content, replace_document_content};
use crate::app::Signex;
use crate::extension::{DocumentContent, DocumentReader};

pub(super) fn symbol(name: &str) -> LibraryContent {
    LibraryContent::Symbol(SymbolFile::from_symbol(Symbol::empty(name)))
}

pub(super) fn footprint(name: &str) -> LibraryContent {
    LibraryContent::Footprint(FootprintFile::from_footprint(Footprint::empty(name)))
}

/// Open `content` at `path` from the writer, as the person; the reply.
pub(super) fn open(
    app: &mut Signex,
    book: &Arc<Mutex<Book>>,
    path: &Path,
    content: LibraryContent,
) -> Result<u64, WriteRefused> {
    queue(
        book,
        open_document_from_content(&writer_id(), path.to_path_buf(), content),
    );
    fire(app);
    let book = book.lock().expect("the book");
    book.opened.last().expect("a reply").result.clone()
}

/// Replace the content at `path` from the writer, as the person; the reply.
fn replace(
    app: &mut Signex,
    book: &Arc<Mutex<Book>>,
    path: &Path,
    content: LibraryContent,
    expected: u64,
) -> Result<u64, WriteRefused> {
    let ask = replace_document_content(&writer_id(), path.to_path_buf(), content, expected);
    queue(book, ask);
    fire(app);
    let book = book.lock().expect("the book");
    book.replaced.last().expect("a reply").result.clone()
}

fn symbol_names(app: &Signex, path: &Path) -> Vec<String> {
    let editor = &app.document_state.symbol_editors[path];
    editor
        .draft
        .file
        .symbols
        .iter()
        .map(|s| s.name.clone())
        .collect()
}

fn names_path(refusal: &WriteRefused, path: &Path) -> bool {
    refusal.to_string().contains(&path.display().to_string())
}

#[test]
fn a_symbol_opened_from_content_is_an_unwritten_tab_the_read_api_sees() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    let content = symbol("Part");
    let LibraryContent::Symbol(file) = &content else {
        unreachable!()
    };
    let id = DocumentId::from_uuid(file.file_uuid).expect("an id");

    let revision = open(&mut app, &book, &path, content.clone()).expect("it opens");

    assert!(!path.exists(), "nothing is on disk before the save");
    assert_eq!(
        app.document_state.library_draft_revision(&path),
        Some(revision)
    );
    assert!(
        (app.document_state.tabs.iter()).any(|tab| tab.path == path),
        "a tab"
    );
    assert!(
        app.document_state.symbol_editors[&path].is_dirty(),
        "unsaved"
    );
    let read = DocumentReader::of(&app)
        .read(id)
        .expect("the read API sees it");
    assert!(
        matches!(read.content, DocumentContent::Symbol(file) if file.symbols[0].name == "Part")
    );
}

#[test]
fn a_replace_against_an_old_revision_is_refused_and_leaves_the_document_unchanged() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    let first = open(&mut app, &book, &path, symbol("First")).expect("it opens");
    let second = replace(&mut app, &book, &path, symbol("Second"), first).expect("replaced");
    assert_ne!(second, first, "the revision moves");
    assert_eq!(symbol_names(&app, &path), ["Second"]);
    let steps = app.document_state.symbol_editors[&path]
        .draft
        .history
        .undo_len();

    let refusal = replace(&mut app, &book, &path, symbol("Third"), first).expect_err("stale");

    assert!(names_path(&refusal, &path), "{refusal}");
    assert_eq!(symbol_names(&app, &path), ["Second"], "unchanged");
    let editor = &app.document_state.symbol_editors[&path];
    assert_eq!(editor.draft.history.undo_len(), steps, "no undo step");
    assert_eq!(editor.draft.revision(), second);
}

#[test]
fn a_replace_is_one_undo_step_and_undo_restores_the_content() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxfpt");
    let (mut app, book) = writer_app();
    let first = open(&mut app, &book, &path, footprint("First")).expect("it opens");
    replace(&mut app, &book, &path, footprint("Second"), first).expect("replaced");
    let editor = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("open");
    assert_eq!(editor.primitive().name, "Second");
    assert_eq!(editor.draft.history.undo_len(), 1, "one undo step");

    assert!(editor.undo());

    assert_eq!(editor.primitive().name, "First");
}

#[test]
fn every_refused_open_and_replace_names_its_path() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, book) = writer_app();
    let there = dir.path().join("there.snxsym");
    std::fs::write(&there, b"taken").expect("fixture: a file");
    let held = dir.path().join("held.snxsym");
    open(&mut app, &book, &held, symbol("Held")).expect("fixture: it opens");
    let cases: Vec<(PathBuf, LibraryContent)> = vec![
        (there, symbol("A")),
        (held, symbol("B")),
        (PathBuf::from("relative.snxsym"), symbol("C")),
        (dir.path().join("wrong.snxfpt"), symbol("D")),
    ];
    for (path, content) in cases {
        let refusal = open(&mut app, &book, &path, content).expect_err("refused");
        assert!(names_path(&refusal, &path), "{}: {refusal}", path.display());
    }
    let never = dir.path().join("never.snxsym");
    let refusal = replace(&mut app, &book, &never, symbol("E"), 0).expect_err("not its own");
    assert!(names_path(&refusal, &never), "{refusal}");
}

/// Review of #4043: the bundled stock library takes no new documents.
#[test]
fn an_open_into_the_stock_library_is_refused_naming_the_path() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, book) = writer_app();
    crate::library::server_gate_tests::mount_local_library(&mut app.library, dir.path(), "Stock");
    let mounted = app.library.open_libraries.last().expect("mounted");
    let root = mounted.root.clone();
    let folder = mounted.root_dir().expect("its folder").to_path_buf();
    app.library.stock_library = Some(root);
    let path = folder.join("new.snxsym");

    let refusal = open(&mut app, &book, &path, symbol("New")).expect_err("stock");

    assert!(names_path(&refusal, &path), "{refusal}");
    assert!(refusal.to_string().contains("stock library"), "{refusal}");
    assert!(!app.document_state.symbol_editors.contains_key(&path));
}

/// Review of #4043: a symbol that is read-only until a save writes its load
/// repair takes no replacement.
#[test]
fn a_replace_of_a_read_only_symbol_is_refused_and_leaves_it_unchanged() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("First")).expect("it opens");
    let editor = app.document_state.symbol_editors.get_mut(&path);
    editor.expect("open").draft.open_repaired(0);
    let at = app
        .document_state
        .library_draft_revision(&path)
        .expect("open");

    let refusal = replace(&mut app, &book, &path, symbol("Second"), at).expect_err("read-only");

    assert!(names_path(&refusal, &path), "{refusal}");
    assert!(refusal.to_string().contains("read-only"), "{refusal}");
    assert_eq!(symbol_names(&app, &path), ["First"], "unchanged");
    assert_eq!(app.document_state.library_draft_revision(&path), Some(at));
}
