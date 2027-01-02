//! What a project lists, and that it is then unsaved, after files were added
//! or a library file was written (#2326).

use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::project_entry_disk::EntryPatch;

/// The project in `dir` listing `top.snxsch`, and its file.
fn project(dir: &Path) -> (Signex, PathBuf) {
    let app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let file = app.document_state.projects[0].path.clone();
    (app, file)
}

fn listed(app: &Signex) -> Vec<String> {
    let sheets = &app.document_state.projects[0].data.sheets;
    sheets.iter().map(|s| s.filename.clone()).collect()
}

fn land_copies(app: &mut Signex, dir: &Path, names: &[&str]) {
    let id = app.document_state.projects[0].id;
    let copied = names.iter().map(|name| Ok(dir.join(name))).collect();
    let _ = app.handle_add_existing_files_copied(id, dir, Ok(copied));
}

/// An edit of the project file moves the sheet edit epoch by one.
#[test]
fn several_files_added_at_once_are_one_change_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = project(dir.path());
    let before = app.document_state.sheet_edit_epoch;

    land_copies(
        &mut app,
        dir.path(),
        &["a.snxsch", "b.snxsch", "main.snxpcb"],
    );

    assert_eq!(listed(&app), ["top.snxsch", "a.snxsch", "b.snxsch"]);
    let board = &app.document_state.projects[0].data.pcb_file;
    assert_eq!(board.as_deref(), Some("main.snxpcb"));
    assert!(app.document_state.is_document_dirty(&file));
    assert_eq!(app.document_state.sheet_edit_epoch, before + 1);
}

#[test]
fn files_the_project_does_not_take_leave_it_saved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = project(dir.path());
    app.document_state.projects[0].data.pcb_file = Some("main.snxpcb".into());
    let refused = ["top.snxsch", "main.snxpcb", "other.snxpcb", "r.snxsym"];

    land_copies(&mut app, dir.path(), &refused);

    assert_eq!(listed(&app), ["top.snxsch"]);
    let board = &app.document_state.projects[0].data.pcb_file;
    assert_eq!(board.as_deref(), Some("main.snxpcb"));
    assert!(!app.document_state.is_document_dirty(&file));
}

/// A new sheet is unsaved work of the project only when the saved file could
/// not be given the entry; a saved file that lists it already needs no save.
#[test]
fn a_new_sheet_leaves_the_project_unsaved_only_when_its_file_lacks_the_entry() {
    for (patch, unsaved) in [
        (EntryPatch::NoProjectFile, true),
        (EntryPatch::Unreadable("damaged".into()), true),
        (EntryPatch::NotListed, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, file) = project(dir.path());
        let id = app.document_state.projects[0].id;
        let sheet = dir.path().join("new.snxsch");

        app.handle_add_new_schematic_written(id, sheet, Ok(patch.clone()), None);

        assert_eq!(listed(&app), ["top.snxsch", "new.snxsch"], "{patch:?}");
        let dirty = app.document_state.is_document_dirty(&file);
        assert_eq!(dirty, unsaved, "{patch:?}");
    }
}

#[test]
fn a_library_file_is_listed_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = project(dir.path());
    let id = app.document_state.projects[0].id;
    let library = dir.path().join("Mine.snxsym");

    let _ = app.handle_add_library_file_written(id, library.clone(), Ok(()));
    assert!(app.document_state.is_document_dirty(&file));
    let entry = app.document_state.projects[0].data.libraries[0].clone();
    assert_eq!(entry.path, Path::new("Mine.snxsym"));
    assert_eq!(entry.library_id, None);

    app.document_state.mark_document_clean(&file);
    let _ = app.handle_add_library_file_written(id, library, Ok(()));
    assert_eq!(app.document_state.projects[0].data.libraries.len(), 1);
    assert!(!app.document_state.is_document_dirty(&file));
}

/// A library found by its id is attached already, wherever its entry points.
#[test]
fn a_primitives_library_is_attached_once_by_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = project(dir.path());
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let library = dir.path().join("Attach.snxlib");
    crate::library::commands::create_library_file(&library, &Default::default()).unwrap();
    let symbol = library.join("symbols").join("r.snxsym");

    app.attach_library_for_path(&symbol);
    assert!(app.document_state.is_document_dirty(&file));
    let entry = app.document_state.projects[0].data.libraries[0].clone();
    assert_eq!(entry.path, Path::new("Attach.snxlib"));
    let open = app.library.library_at(&library).expect("mounted");
    assert_eq!(entry.library_id, Some(open.library_id));

    app.document_state.mark_document_clean(&file);
    app.document_state.projects[0].data.libraries[0].path = "elsewhere.snxlib".into();
    app.attach_library_for_path(&symbol);
    assert_eq!(app.document_state.projects[0].data.libraries.len(), 1);
    assert!(!app.document_state.is_document_dirty(&file));
}
