//! #4217: a relative shared library in a project file is read from the
//! project's folder, not from the folder Signex was started in. The project
//! is opened through `update` from a temporary folder, never the test's
//! working folder, and its library mounts under the one spelling the
//! library state compares by.

use signex_app::app::{FileMsg, Message, Signex};

use crate::library_read_only_mount::library_with_rows;

#[test]
fn a_relative_shared_library_mounts_from_the_project_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let start = std::env::current_dir().expect("the start folder");
    let common = tmp.path().join("common");
    std::fs::create_dir_all(&common).expect("library folder");
    let (library, _) = library_with_rows(&common, "Relative Common", 1);
    let dir = tmp.path().join("P");
    std::fs::create_dir_all(&dir).expect("project folder");
    let project = dir.join("P.snxprj");
    let text = serde_json::json!({
        "format": "snxprj/1", "name": "P", "dir": "", "sheets": [],
        "schematic_root": null, "pcb_file": null,
        "libraries": [{"path": "../common/stock.snxlib", "kind": "shared"}],
        "enable_git": false, "variant_definitions": [], "active_variant": null,
    });
    std::fs::write(&project, text.to_string()).expect("the project file");
    // Read from the start folder, the entry names no library.
    assert!(!start.join("../common/stock.snxlib").exists());

    let (mut app, _startup) = Signex::new();
    crate::settle_support::settle(&mut app, Message::File(FileMsg::Opened(Some(project))));

    assert_eq!(app.document_state.projects.len(), 1, "the project opened");
    assert_eq!(library, common.join("stock.snxlib"));
    let mounted = app.library.library_at(&library);
    assert!(
        mounted.is_some(),
        "the library mounts from the project folder"
    );
}
