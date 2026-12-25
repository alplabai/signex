//! #3829: renaming a project's own library re-points the saved `.snxprj`
//! through its link: the link stays, and the file it points to gets the new
//! name, as a normal save keeps the link. Unix only: making a link on
//! Windows needs a privilege a test run may not have.

use std::path::{Path, PathBuf};

use signex_types::project::{LibraryRetarget, parse_project};

use crate::app::Signex;
use crate::app::path_op_jobs::{LibraryRenameJob, LibraryRollbackJob};
use crate::app::path_ops::LibraryRenameIo;
use crate::io_ports::LocalSavedProject;

/// A project folder whose `.snxprj` is a link to a file in another folder,
/// listing the project-local library `alpha.snxlib`. Returns the link, the
/// file it points to and the library.
fn linked_project(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let project_dir = root.join("proj");
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(&project_dir).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    let body = serde_json::json!({
        "name": "proj", "dir": "", "schematic_root": null, "pcb_file": null,
        "libraries": [{"path": "alpha.snxlib", "kind": "project_local", "library_id": null}],
    });
    let real = elsewhere.join("proj.snxprj");
    std::fs::write(&real, body.to_string()).unwrap();
    let link = project_dir.join("proj.snxprj");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let library = project_dir.join("alpha.snxlib");
    std::fs::write(&library, b"x").unwrap();
    (link, real, library)
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .unwrap()
        .file_type()
        .is_symlink()
}

fn listed_library(project_file: &Path) -> PathBuf {
    let saved = parse_project(project_file).unwrap();
    saved.libraries[0].path.clone()
}

#[test]
fn a_library_rename_keeps_a_linked_project_file_a_link() {
    let tmp = tempfile::tempdir().unwrap();
    let (link, real, old) = linked_project(tmp.path());
    let new = old.with_file_name("beta.snxlib");
    let (app, _task) = Signex::new();
    let job = LibraryRenameJob {
        old,
        new: new.clone(),
        project_path: link.clone(),
        saves: app.document_state.document_saves.barrier(),
    };

    let outcome = job.run(&LocalSavedProject::default());

    assert!(
        matches!(outcome, LibraryRenameIo::Moved(LibraryRetarget::Patched)),
        "{outcome:?}"
    );
    assert!(is_link(&link), "the link was replaced");
    assert_eq!(listed_library(&real), PathBuf::from("beta.snxlib"));
    assert!(new.exists());
}

#[test]
fn a_rename_rollback_keeps_a_linked_project_file_a_link() {
    let tmp = tempfile::tempdir().unwrap();
    let (link, real, old) = linked_project(tmp.path());
    let new = old.with_file_name("beta.snxlib");
    std::fs::rename(&old, &new).unwrap();
    let body = std::fs::read_to_string(&real).unwrap();
    std::fs::write(&real, body.replace("alpha.snxlib", "beta.snxlib")).unwrap();
    let job = LibraryRollbackJob {
        old: old.clone(),
        new,
        project_path: link.clone(),
        patched: true,
    };

    let (patch_undo, moved_back) = job.run(&LocalSavedProject::default());

    assert_eq!(patch_undo, Ok(()));
    assert_eq!(moved_back, Ok(()));
    assert!(is_link(&link), "the link was replaced");
    assert_eq!(listed_library(&real), PathBuf::from("alpha.snxlib"));
    assert!(old.exists());
}
