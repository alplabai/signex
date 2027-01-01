//! #3076: the library flows that change a project's library list leave a
//! held project file as it is: Remove from Project and Locate of a missing
//! library, and a library primitive saved into a library the project does
//! not list yet.

use super::missing_mount_tests::{add_project, two_missing};
use super::*;
use crate::app::document_lease::tests::{hold, holder_host};
use crate::library::LibraryMessage;

fn held_app() -> (
    Signex,
    std::path::PathBuf,
    std::path::PathBuf,
    tempfile::TempDir,
) {
    let (host, book) = holder_host();
    let (app, _task) = Signex::new();
    let mut app = app.with_extensions(host);
    let (a, _b, _id, dir) = two_missing(&mut app);
    let project = app.document_state.projects[0].path.clone();
    hold(&book, &project);
    (app, a, project, dir)
}

fn listed(app: &Signex) -> Vec<std::path::PathBuf> {
    let data = &app.document_state.projects[0].data;
    data.libraries
        .iter()
        .map(|e| data.resolve_library_path(e))
        .collect()
}

#[test]
fn remove_from_project_leaves_a_held_project_file_listing_the_library() {
    use crate::library::recovery::LibraryMissingChoice::RemoveFromProject;
    let (mut app, _a, project, _dir) = held_app();
    let before = listed(&app);

    let _ = app.update(Message::Library(LibraryMessage::RecoveryLibraryMissing(
        RemoveFromProject,
    )));

    assert_eq!(listed(&app), before);
    assert!(!app.document_state.is_document_dirty(&project));
}

#[test]
fn locate_leaves_a_held_project_files_entry_where_it_was() {
    let (mut app, a, project, _dir) = held_app();
    let before = listed(&app);
    let moved = a.with_file_name("moved.snxlib");
    crate::library::commands::create_library_file(&moved, &Default::default()).unwrap();

    let _ = app.repoint_missing_library(&a, moved.clone());

    assert!(app.library.library_at(&moved).is_some(), "the pick mounted");
    assert_eq!(listed(&app), before);
    assert!(!app.document_state.is_document_dirty(&project));
}

/// The held project still lists the missing library, so the dialog asking
/// about it stays: it is not dropped as answered.
#[test]
fn locate_into_a_held_project_keeps_the_missing_librarys_dialog() {
    let (mut app, a, _project, _dir) = held_app();
    let asking = |app: &Signex| match &app.library.recovery {
        Some(crate::library::recovery::RecoveryDialog::LibraryMissing { path }) => {
            Some(path.clone())
        }
        _ => None,
    };
    assert_eq!(asking(&app), Some(a.clone()), "fixture: a is asked about");
    let moved = a.with_file_name("moved.snxlib");
    crate::library::commands::create_library_file(&moved, &Default::default()).unwrap();

    let _ = app.repoint_missing_library(&a, moved);

    assert_eq!(asking(&app), Some(a), "the dialog for a stays open");
}

#[test]
fn a_saved_primitive_does_not_attach_its_library_to_a_held_project() {
    let (host, book) = holder_host();
    let (app, _task) = Signex::new();
    let mut app = app.with_extensions(host);
    let id = add_project(&mut app, &[]);
    app.document_state.active_project = Some(id);
    let project = app.document_state.projects[0].path.clone();
    hold(&book, &project);
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("Attach.snxlib");
    crate::library::commands::create_library_file(&lib, &Default::default()).unwrap();
    let warning = "Attach.snxlib not attached: the project file is held";
    // The attach is refused by the app's handler, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    app.attach_library_for_path(&lib.join("symbols").join("r.snxsym"));

    assert!(app.document_state.projects[0].data.libraries.is_empty());
    assert!(!app.document_state.is_document_dirty(&project));
    assert_eq!(caught.count(warning), 1);
}
