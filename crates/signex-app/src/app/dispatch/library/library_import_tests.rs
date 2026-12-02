//! #3076: an imported library is put on its project only when the project
//! file's lease hook grants the edit.

use std::path::PathBuf;

use crate::app::Signex;
use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::handlers::menu::export::tests::app_workspace;

const ON_DISK: &str = "the project file as it is";

/// A project in a folder of its own, its file on disk, with the lease
/// holder installed; the imported library's file.
fn imported(
    dir: &std::path::Path,
) -> (
    Signex,
    PathBuf,
    PathBuf,
    std::sync::Arc<std::sync::Mutex<crate::app::document_lease::tests::LeaseBook>>,
) {
    let (host, book) = holder_host();
    let app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    let project = app.document_state.projects[0].path.clone();
    std::fs::write(&project, ON_DISK).expect("the project file");
    (app, project, dir.join("lib/imported.snxlib"), book)
}

#[test]
fn a_held_project_does_not_take_the_imported_library() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, project, library, book) = imported(dir.path());
    hold(&book, &project);
    let before = crate::diagnostics::said_on_this_thread();

    app.add_imported_library_to_project(&project, &library, Some(uuid::Uuid::now_v7()));

    assert!(
        app.document_state.projects[0].data.libraries.is_empty(),
        "not listed"
    );
    assert!(
        !app.document_state.is_document_dirty(&project),
        "not dirtied"
    );
    assert_eq!(std::fs::read_to_string(&project).unwrap(), ON_DISK);
    assert_eq!(
        crate::diagnostics::said_on_this_thread(),
        before + 1,
        "Messages says why, once"
    );
}

/// The same import on a project nobody holds lists the library, so the
/// refusal above is the hook's doing.
#[test]
fn a_free_project_takes_the_imported_library() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, project, library, _book) = imported(dir.path());

    app.add_imported_library_to_project(&project, &library, Some(uuid::Uuid::now_v7()));

    assert_eq!(
        app.document_state.projects[0].data.libraries.len(),
        1,
        "listed"
    );
    assert!(
        app.document_state.is_document_dirty(&project),
        "to be saved"
    );
}
