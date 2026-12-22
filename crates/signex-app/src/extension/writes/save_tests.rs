//! #4043: a save an extension asks for goes through the normal save path
//! and answers with the finished write; a refused or failed save says so
//! and writes no file.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_library::SymbolFile;

use super::library_tests::{footprint, open, symbol};
use super::test_writer::{Book, Fire, FireLater, fire, queue, send_as, send_to};
use super::test_writer::{other_id, two_writers_app, writer_app, writer_id, writer_in};
use super::{WriteRefused, open_document_from_content, replace_document_content, save_document};
use crate::app::{Signex, app_workspace};
use crate::extension::{PermissionClass, Requester};
use crate::library::NewLibraryDefaults;
use crate::task_driver::TaskDriver;

/// Ask the writer to save `path` as `requester`; the reply.
fn save_as(
    app: &mut Signex,
    book: &Arc<Mutex<Book>>,
    path: &Path,
    requester: Requester,
) -> Result<(), WriteRefused> {
    queue(book, save_document(&writer_id(), path.to_path_buf()));
    send_as(app, requester, Fire);
    last_save(book)
}

/// The last save reply the writer got.
fn last_save(book: &Arc<Mutex<Book>>) -> Result<(), WriteRefused> {
    let book = book.lock().expect("the book");
    book.saved.last().expect("a reply").result.clone()
}

/// Ask the writer to replace the content at `path`; the reply.
fn replace_from_writer(
    app: &mut Signex,
    book: &Arc<Mutex<Book>>,
    path: &Path,
    expected: u64,
) -> Result<u64, WriteRefused> {
    let ask = replace_document_content(&writer_id(), path.to_path_buf(), symbol("Mine"), expected);
    queue(book, ask);
    fire(app);
    let book = book.lock().expect("the book");
    book.replaced.last().expect("a reply").result.clone()
}

/// The names in `dir`, sorted.
fn listing(dir: &Path) -> Vec<PathBuf> {
    let mut names: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("the folder reads")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    names.sort();
    names
}

fn says(refusal: &WriteRefused, what: &str, path: &Path) -> bool {
    let text = refusal.to_string();
    text.contains(what) && text.contains(&path.display().to_string())
}

#[test]
fn a_document_opened_from_content_reads_the_same_after_a_save_and_reopen() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("Part")).expect("it opens");
    assert!(!path.exists(), "nothing is on disk before the save");

    save_as(&mut app, &book, &path, Requester::Person).expect("the save finished");

    let bytes = std::fs::read(&path).expect("the file is there once the reply came");
    let reopened = SymbolFile::from_bytes(&bytes).expect("it reads back");
    let editor = &app.document_state.symbol_editors[path.as_path()];
    let shape = |file: &SymbolFile| -> Vec<(uuid::Uuid, String, usize)> {
        (file.symbols.iter())
            .map(|s| (s.uuid, s.name.clone(), s.pins.len()))
            .collect()
    };
    assert_eq!(shape(&reopened), shape(&editor.draft.file));
    assert_eq!(reopened.symbols[0].name, "Part");
    assert!(!editor.is_dirty(), "the saved document reads clean");
}

#[test]
fn a_refused_save_reports_it_and_the_folder_listing_is_unchanged() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("Part")).expect("it opens");
    let before = listing(dir.path());
    let editor = Requester::CommandClient {
        admitted: PermissionClass::Edit,
    };

    let refusal = save_as(&mut app, &book, &path, editor).expect_err("no disk write");

    assert_eq!(
        refusal,
        WriteRefused::NotPermitted {
            needed: PermissionClass::DiskWrite,
            admitted: PermissionClass::Edit,
        }
    );
    let never = dir.path().join("never.snxsym");
    let refusal = save_as(&mut app, &book, &never, Requester::Person).expect_err("not its own");
    assert!(
        refusal.to_string().contains(&never.display().to_string()),
        "{refusal}"
    );
    assert_eq!(listing(dir.path()), before, "no file was written");
}

/// The look at the path before the first save cannot tell what is there
/// (its folder's name is taken by a file): refused before any write.
#[test]
fn a_save_whose_path_cannot_be_looked_at_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("blocker").join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("Part")).expect("it opens");
    std::fs::write(dir.path().join("blocker"), b"a file").expect("fixture: the blocker");
    let before = listing(dir.path());

    let refusal = save_as(&mut app, &book, &path, Requester::Person).expect_err("not written");

    assert!(
        refusal.to_string().contains(&path.display().to_string()),
        "{refusal}"
    );
    assert_eq!(listing(dir.path()), before, "no file was written");
}

/// Review of #4043: a file that appears at the path after the open is left
/// as it is; the first save never merges into it.
#[test]
fn a_file_that_appears_after_the_open_is_left_byte_identical_and_the_save_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("Part")).expect("it opens");
    std::fs::write(&path, b"the person's own file").expect("fixture: a file appears");

    let refusal = save_as(&mut app, &book, &path, Requester::Person).expect_err("refused");

    assert!(says(&refusal, "a file appeared there", &path), "{refusal}");
    let bytes = std::fs::read(&path).expect("the file is still there");
    assert_eq!(bytes, b"the person's own file", "left byte-identical");
    assert!(!app.extensions.written.is_written(&path));
}

/// Review of #4043: a save asked while another save of the document runs is
/// refused, not queued, so the reply always reports a finished write.
#[test]
fn a_save_while_another_save_of_the_document_runs_is_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("Part")).expect("it opens");
    // A write began and its completion is not handled yet.
    let running = app.document_state.document_saves.begin_work(path.clone());
    drop(running);

    let refusal = save_as(&mut app, &book, &path, Requester::Person).expect_err("refused");

    assert!(says(&refusal, "still running", &path), "{refusal}");
    assert!(!path.exists(), "no file was written");
}

/// Review of #4043: a write that fails once the save has started (here a
/// command client's save, from a deferred task, through a library its
/// project does not list as project-local, which the write refuses) is
/// reported as failed, writes nothing and leaves the document unwritten.
#[test]
fn a_clients_deferred_save_through_an_unlisted_library_fails_and_writes_nothing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, book) = writer_in(app_workspace(&dir.path().to_string_lossy(), &[]));
    let vendor = dir.path().join("vendor");
    std::fs::create_dir_all(vendor.join("footprints")).expect("fixture: folders");
    let library = format!("vendor-{}.snxlib", uuid::Uuid::now_v7().simple());
    crate::library::commands::create_library_file(
        &vendor.join(&library),
        &NewLibraryDefaults::default(),
    )
    .expect("fixture: a library");
    let path = vendor.join("footprints").join("X.snxfpt");
    open(&mut app, &book, &path, footprint("X")).expect("it opens");
    let before = listing(&vendor.join("footprints"));
    let writer = Requester::CommandClient {
        admitted: PermissionClass::DiskWrite,
    };

    queue(&book, save_document(&writer_id(), path.clone()));
    send_as(&mut app, writer, FireLater);

    let refusal = last_save(&book).expect_err("not written");
    assert!(
        says(&refusal, "not listed as project-local", &path),
        "{refusal}"
    );
    assert_eq!(listing(&vendor.join("footprints")), before, "no file");
    assert!(!app.extensions.written.is_written(&path));
    assert!(app.document_state.footprint_editors[&path].is_dirty());
}

/// Review of #4043: once the document's last tab closed, what opens at the
/// path later (the person's own file) is not the extension's to replace or
/// save.
#[test]
fn after_its_tab_closes_the_extension_no_longer_owns_what_opens_at_the_path() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("Part")).expect("it opens");
    save_as(&mut app, &book, &path, Requester::Person).expect("the save finished");
    let idx = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("its tab");
    let task = app.close_tab_now(idx);
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the close settles");
    let bytes = std::fs::read(&path).expect("the saved file");
    let file = SymbolFile::from_bytes(&bytes).expect("it reads back");
    app.open_symbol_editor_tab(path.clone(), file);
    let revision = (app.document_state.library_draft_revision(&path)).expect("open again");

    let replaced = replace_from_writer(&mut app, &book, &path, revision);
    let saved = save_as(&mut app, &book, &path, Requester::Person);

    let refusal = replaced.expect_err("not its document any more");
    assert!(says(&refusal, "did not open", &path), "{refusal}");
    let refusal = saved.expect_err("not its document any more");
    assert!(says(&refusal, "did not open", &path), "{refusal}");
    assert_eq!(std::fs::read(&path).expect("the file"), bytes, "unchanged");
}

/// Review of #4043: a document another extension opened is not the
/// writer's, though it is open at the same path.
#[test]
fn a_document_another_extension_opened_is_not_the_writers_to_replace_or_save() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("theirs.snxsym");
    let (mut app, book, other_book) = two_writers_app();
    let ask = open_document_from_content(&other_id(), path.clone(), symbol("Theirs"));
    queue(&other_book, ask);
    send_to(&mut app, other_id(), Requester::Person, Fire);
    let opened = other_book.lock().expect("the book").opened.last().cloned();
    let revision = opened.expect("a reply").result.expect("it opens");

    let replaced = replace_from_writer(&mut app, &book, &path, revision);
    let saved = save_as(&mut app, &book, &path, Requester::Person);

    let refusal = replaced.expect_err("not the writer's");
    assert!(says(&refusal, "did not open", &path), "{refusal}");
    let refusal = saved.expect_err("not the writer's");
    assert!(says(&refusal, "did not open", &path), "{refusal}");
    let editor = &app.document_state.symbol_editors[&path];
    assert_eq!(editor.draft.file.symbols[0].name, "Theirs", "unchanged");
    assert!(!path.exists(), "no file was written");
}

/// The writer opens and saves `a.snxsym`, the person moves it to
/// `b.snxsym` with `move_it`, then opens a document of their own at
/// `a.snxsym`: the writer may neither replace nor save it.
fn moved_then_reopened(move_it: fn(&mut Signex, &Path, &Path)) {
    let dir = tempfile::tempdir().expect("a folder");
    let (a, b) = (dir.path().join("a.snxsym"), dir.path().join("b.snxsym"));
    let (mut app, book) = writer_app();
    open(&mut app, &book, &a, symbol("Part")).expect("it opens");
    save_as(&mut app, &book, &a, Requester::Person).expect("the save finished");
    move_it(&mut app, &a, &b);
    let persons = SymbolFile::from_symbol(signex_library::Symbol::empty("Persons"));
    app.open_symbol_editor_tab(a.clone(), persons);
    let revision = (app.document_state.library_draft_revision(&a)).expect("the person's");

    let replaced = replace_from_writer(&mut app, &book, &a, revision);
    let saved = save_as(&mut app, &book, &a, Requester::Person);

    let refusal = replaced.expect_err("not the writer's");
    assert!(says(&refusal, "did not open", &a), "{refusal}");
    let refusal = saved.expect_err("not the writer's");
    assert!(says(&refusal, "did not open", &a), "{refusal}");
    let editor = &app.document_state.symbol_editors[&a];
    assert_eq!(editor.draft.file.symbols[0].name, "Persons", "unchanged");
    assert!(
        !a.exists(),
        "nothing was written over the person's document"
    );
}

/// Review of #4043: a rename moves the document away; what the person
/// opens at the old path is not the extension's.
#[test]
fn after_a_rename_the_extension_no_longer_owns_what_opens_at_the_old_path() {
    moved_then_reopened(|app, a, b| {
        std::fs::rename(a, b).expect("the file moves");
        app.rekey_document(a, b);
    });
}

/// Review of #4043: so does a Save As, which re-keys the draft first.
#[test]
fn after_a_save_as_the_extension_no_longer_owns_what_opens_at_the_old_path() {
    moved_then_reopened(|app, a, b| {
        std::fs::rename(a, b).expect("the file moves");
        app.retarget_primitive(a, b, None).expect("the draft moves");
    });
}

/// docs/EXTENSION_API.md, "The first save looks first": a draft the person
/// saved first with their own Save is refused by the extension's save, and
/// the person's file is left as it is.
#[test]
fn a_draft_the_person_saved_first_is_refused_by_the_extensions_save() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("part.snxsym");
    let (mut app, book) = writer_app();
    open(&mut app, &book, &path, symbol("Part")).expect("it opens");
    let task = app
        .save_primitive_tab_explicitly(&path)
        .expect("the save starts");
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the person's save settles");
    let bytes = std::fs::read(&path).expect("the person's save wrote the file");

    let saved = save_as(&mut app, &book, &path, Requester::Person);

    let refusal = saved.expect_err("the file at the path is the person's");
    assert!(says(&refusal, "a file appeared", &path), "{refusal}");
    assert_eq!(std::fs::read(&path).expect("the file"), bytes, "unchanged");
}
