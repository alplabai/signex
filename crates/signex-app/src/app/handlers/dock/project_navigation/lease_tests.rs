//! #3076: the project file lists the project's files, so an extension that
//! holds it refuses every change of that list before any file is copied,
//! written, moved or deleted: Add Existing, Add New, Remove and Delete, the
//! renames, and a new library file.

use std::path::{Path, PathBuf};

use super::add_tests::run_task;
use crate::app::document_lease::tests::{HELD_REASON, LeaseBook, hold, holder_host};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::project_entry_disk::EntryPatch;
use crate::app::{Message, ProjectMsg, RemoveChoice, RemoveDialogState, Signex};
use crate::library::LibraryMessage;

type Book = std::sync::Arc<std::sync::Mutex<LeaseBook>>;

/// A project in `dir` listing `top.snxsch`, its project file held.
fn held_project(dir: &Path) -> (Signex, Book, PathBuf) {
    let app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let (host, book) = holder_host();
    let app = app.with_extensions(host);
    let project = app.document_state.projects[0].path.clone();
    hold(&book, &project);
    (app, book, project)
}

fn listed(app: &Signex) -> Vec<String> {
    let sheets = &app.document_state.projects[0].data.sheets;
    sheets.iter().map(|s| s.filename.clone()).collect()
}

/// The open notice card's text, in English.
fn notice(app: &Signex) -> String {
    let notice = app.document_view.error_notice.as_ref().expect("a card");
    signex_i18n::RenderTranslatable::render_en_us(&notice.detail)
}

#[test]
fn add_existing_on_a_held_project_copies_and_lists_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let picked = outside.path().join("Copied.snxsch");
    std::fs::write(&picked, b"x").unwrap();
    let (mut app, _book, project) = held_project(dir.path());
    let id = app.document_state.projects[0].id;

    let task = app.update(Message::Project(ProjectMsg::AddExistingFilePicked {
        project_id: id,
        paths: Some(vec![picked]),
    }));
    run_task(&mut app, task);

    assert!(!dir.path().join("Copied.snxsch").exists(), "nothing copied");
    assert_eq!(listed(&app), ["top.snxsch"]);
    assert!(!app.document_state.is_document_dirty(&project));
    assert!(notice(&app).contains(HELD_REASON), "{}", notice(&app));
}

#[test]
fn a_copy_landing_on_a_project_held_meanwhile_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, project) = held_project(dir.path());
    let id = app.document_state.projects[0].id;
    let copied = dir.path().join("Copied.snxsch");
    std::fs::write(&copied, b"x").unwrap();
    let warning = "copied into the project folder but not listed in the project";
    // The landing is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    let _ = app.update(Message::Project(ProjectMsg::AddExistingFilesCopied {
        project_id: id,
        project_dir: PathBuf::new(),
        results: Ok(vec![Ok(copied)]),
    }));

    assert_eq!(listed(&app), ["top.snxsch"]);
    assert!(!app.document_state.is_document_dirty(&project));
    assert_eq!(caught.count(warning), 1);
}

fn land_new_sheet(app: &mut Signex, path: PathBuf, patch: EntryPatch) {
    let _ = app.update(Message::Project(ProjectMsg::AddNewSchematicWritten {
        project_id: app.document_state.projects[0].id,
        path,
        result: Ok(patch),
        designators: None,
    }));
}

#[test]
fn a_new_sheet_landing_on_a_project_held_meanwhile_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, project) = held_project(dir.path());
    let fresh = dir.path().join("LateFresh.snxsch");
    std::fs::write(&fresh, b"x").unwrap();
    let warning = "LateFresh.snxsch was written in the project folder but not listed";
    let caught = crate::test_scope::OwnLines::begin();

    for patch in [
        EntryPatch::NoProjectFile,
        EntryPatch::Unreadable("x".into()),
    ] {
        land_new_sheet(&mut app, fresh.clone(), patch);
    }

    assert_eq!(listed(&app), ["top.snxsch"]);
    assert!(!app.document_state.is_document_dirty(&project));
    assert_eq!(caught.count(warning), 2);
}

/// The worker already rewrote the saved project file: memory follows disk,
/// and Messages says the held file was changed.
#[test]
fn a_new_sheet_the_saved_project_already_lists_is_followed_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, project) = held_project(dir.path());
    let fresh = dir.path().join("Patched.snxsch");
    std::fs::write(&fresh, b"x").unwrap();
    let warning = "Added Patched.snxsch: the saved project file was patched by a write";
    let caught = crate::test_scope::OwnLines::begin();

    land_new_sheet(
        &mut app,
        fresh,
        EntryPatch::Patched(Default::default(), crate::persist::ContentHash::of(b"")),
    );

    assert_eq!(listed(&app), ["top.snxsch", "Patched.snxsch"]);
    assert!(!app.document_state.is_document_dirty(&project));
    assert_eq!(caught.count(warning), 1);
}

/// The held project file the worker patched is not committed to project
/// git; the same landing on a project nobody holds is.
#[test]
fn a_patched_project_file_held_meanwhile_is_not_committed() {
    let commits = |held: bool| {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, book, _project) = held_project(dir.path());
        if !held {
            book.lock().expect("the book").held.clear();
        }
        app.document_state.projects[0].data.enable_git = true;
        crate::app::agent::journal::tests_support::bound_project(&mut app, dir.path());
        let fresh = dir.path().join("Patched.snxsch");
        std::fs::write(&fresh, b"x").unwrap();
        land_new_sheet(
            &mut app,
            fresh,
            EntryPatch::Patched(Default::default(), crate::persist::ContentHash::of(b"")),
        );
        // A queued commit is started at once; its file counts until it ends.
        (app.document_state.version_queue.files())
            .any(|file| file.root == dir.path() && file.path == Path::new("ProjectA.snxprj"))
    };

    assert!(commits(false), "fixture: a landing commits");
    assert!(!commits(true));
}

#[test]
fn add_new_on_a_held_project_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, book, project) = held_project(dir.path());
    let id = app.document_state.projects[0].id;
    let fresh = dir.path().join("Fresh.snxsch");

    let task = app.update(Message::Project(ProjectMsg::AddNewSchematicPicked {
        project_id: id,
        path: Some(fresh.clone()),
        choice: None,
    }));
    run_task(&mut app, task);

    assert!(!fresh.exists(), "no sheet written");
    assert_eq!(listed(&app), ["top.snxsch"]);
    let asked = book.lock().expect("the book").asked.clone();
    assert!(asked.contains(&(project, crate::extension::EditKind::Edit)));
}

#[test]
fn remove_and_delete_on_a_held_project_are_refused_before_anything_moves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, _project) = held_project(dir.path());
    let top = dir.path().join("top.snxsch");
    std::fs::write(&top, b"x").unwrap();
    let state = RemoveDialogState {
        target_path: top.clone(),
        tree_path: vec![0],
        project_id: Some(app.document_state.projects[0].id),
        display_name: "top.snxsch".into(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    };
    for choice in [RemoveChoice::ExcludeFromProject, RemoveChoice::DeleteFile] {
        app.document_view.error_notice = None;
        assert!(app.refuse_remove(&state, choice), "{choice:?}");
        assert!(notice(&app).contains(HELD_REASON), "{choice:?}");
    }
    assert!(top.exists());
    assert_eq!(listed(&app), ["top.snxsch"]);
}

fn rename_dialog(target: PathBuf, buffer: &str, project: bool) -> crate::app::RenameDialogState {
    crate::app::RenameDialogState {
        target_path: target,
        tree_path: vec![0],
        project_id: None,
        buffer: buffer.into(),
        error: None,
        is_project_rename: project,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }
}

#[test]
fn a_rename_of_a_listed_file_or_of_the_project_is_refused_in_the_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, project) = held_project(dir.path());
    let top = dir.path().join("top.snxsch");
    std::fs::write(&top, b"x").unwrap();
    for state in [
        rename_dialog(top.clone(), "renamed.snxsch", false),
        rename_dialog(project.clone(), "Renamed", true),
    ] {
        app.ui_state.rename_dialog = Some(Box::new(state));
        let task = app.handle_rename_submit();
        run_task(&mut app, task);
        let dialog = app.ui_state.rename_dialog.as_ref().expect("stays open");
        let error = dialog.error.clone().unwrap_or_default();
        assert!(error.contains(HELD_REASON), "{error}");
    }
    assert!(top.exists() && !dir.path().join("renamed.snxsch").exists());
    assert_eq!(listed(&app), ["top.snxsch"]);
}

#[test]
fn a_new_library_file_on_a_held_project_is_neither_written_nor_listed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, _project) = held_project(dir.path());
    let id = app.document_state.projects[0].id;
    let lib = dir.path().join("Mine.snxsym");

    let task = app.handle_add_library_symbol_file_picked(id, lib.clone());
    run_task(&mut app, task);
    assert!(!lib.exists(), "nothing written");

    // A write that landed after the hold began: on disk, not listed.
    std::fs::write(&lib, b"").unwrap();
    let _ = app.update(Message::Library(LibraryMessage::AddLibraryFileWritten {
        project_id: id,
        path: lib,
        result: Ok(()),
    }));
    assert!(app.document_state.projects[0].data.libraries.is_empty());
}

/// What the place of the file says comes before who holds the project: a
/// lease alone raises no card.
#[test]
fn a_branch_switch_is_named_before_the_hold_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, _project) = held_project(dir.path());
    let id = app.document_state.projects[0].id;
    let lib = dir.path().join("Mine.snxsym");

    let _ = app.handle_add_library_symbol_file_picked(id, lib.clone());
    assert!(app.document_view.error_notice.is_none(), "the hold alone");
    app.document_state.branch_switch = Some(dir.path().to_path_buf());
    let _ = app.handle_add_library_symbol_file_picked(id, lib.clone());
    let card = notice(&app);
    assert!(card.contains("A branch switch of"), "{card}");
    assert!(app.document_state.project_writes.is_empty());
}

/// #3829: a library rename re-points the owning project file on a worker, so
/// a held project file refuses it in the dialog before the library moves or
/// the project file is written.
#[test]
fn a_library_rename_on_a_held_project_moves_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _book, project) = held_project(dir.path());
    let library = dir.path().join("Parts").join("Parts.snxlib");
    std::fs::create_dir_all(library.parent().unwrap()).unwrap();
    std::fs::write(&library, b"format = \"snxlib/2\"\n").unwrap();
    let saved = std::fs::read(&project).ok();

    let state = rename_dialog(library.clone(), "Renamed.snxlib", false);
    app.ui_state.rename_dialog = Some(Box::new(state));
    let task = app.handle_rename_submit();
    run_task(&mut app, task);

    let dialog = app.ui_state.rename_dialog.as_ref().expect("stays open");
    let error = dialog.error.clone().unwrap_or_default();
    assert!(error.contains(HELD_REASON), "{error}");
    assert!(library.exists(), "the library did not move");
    assert!(!library.with_file_name("Renamed.snxlib").exists());
    assert_eq!(
        std::fs::read(&project).ok(),
        saved,
        "the project file is as it was"
    );
}
