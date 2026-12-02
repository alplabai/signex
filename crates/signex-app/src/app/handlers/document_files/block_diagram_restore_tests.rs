//! #3053 — History restores a block diagram: the file is rewritten from the
//! revision, the open diagram becomes what it holds, and a restore over
//! unsaved edits asks first, as it does for a sheet.

use std::path::{Path, PathBuf};

use super::restore_commit_tests::{commit_revision, restore};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Signex, TabKind};
use crate::task_driver::TaskDriver;

const DCDC: &str =
    include_str!("../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

/// The same diagram with its first block renamed: a later revision.
fn renamed() -> String {
    DCDC.replacen("name = \"Power In\"", "name = \"Power Input\"", 1)
}

fn has_block(app: &Signex, path: &Path, name: &str) -> bool {
    let editor = &app.document_state.block_diagrams.editors[path];
    editor.diagram.blocks.iter().any(|block| block.name == name)
}

/// The project at `dir` with git on, and the diagram at `path` open in its tab.
fn app_showing(dir: &Path, path: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let task = app.open_block_diagram_file(path.to_path_buf());
    TaskDriver::new().settle(&mut app, task).expect("settles");
    let tab = (app.document_state.tabs.iter())
        .position(|tab| matches!(&tab.kind, TabKind::BlockDiagram(p) if p == path))
        .expect("the diagram has a tab");
    app.document_state.active_tab = tab;
    app
}

/// Two revisions of `name.snxblk`: the sha of the first and the second's path.
fn two_revisions(dir: &Path, first: &str, second: &str) -> (String, PathBuf) {
    let path = dir.join("dcdc.snxblk");
    let sha = commit_revision(dir, &path, first);
    commit_revision(dir, &path, second);
    (sha, path)
}

#[test]
fn history_offers_the_diagram_file_and_restores_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (sha, path) = two_revisions(dir.path(), DCDC, &renamed());
    let mut app = app_showing(dir.path(), &path);
    assert!(has_block(&app, &path, "Power Input"));
    assert_eq!(app.history_target_path(), Some(path.clone()));

    restore(&mut app, &sha);

    assert_eq!(std::fs::read_to_string(&path).expect("read"), DCDC);
    assert!(has_block(&app, &path, "Power In"), "the diagram follows");
    let editor = &app.document_state.block_diagrams.editors[&path];
    assert!(!editor.is_dirty(), "it matches the restored file");
    assert!(editor.undo.is_empty(), "a new history");
    assert!(!app.document_state.is_document_dirty(&path));
    let pending = &app.document_state.pending_git_commits;
    assert_eq!(pending.len(), 1, "exactly one commit queued");
    assert!(pending[0].message.starts_with("Restore "));
}

#[test]
fn restoring_over_unsaved_edits_asks_first_and_then_replaces_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (sha, path) = two_revisions(dir.path(), DCDC, &renamed());
    let mut app = app_showing(dir.path(), &path);
    let editor = app
        .document_state
        .block_diagrams
        .editors
        .get_mut(&path)
        .expect("open");
    editor.record(editor.diagram.clone(), 10);
    editor.diagram.blocks.clear();
    app.document_state.sync_block_diagram_dirty(&path);
    assert!(app.document_state.is_document_dirty(&path));

    let _ = app.click_restore_on_listed_history(&sha);
    assert_eq!(
        app.document_view.history.pending_restore.as_deref(),
        Some(sha.as_str()),
        "the first click arms the confirmation"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        renamed(),
        "nothing was written"
    );
    assert!(
        app.document_state.block_diagrams.editors[&path]
            .diagram
            .blocks
            .is_empty()
    );

    restore(&mut app, &sha);

    assert_eq!(std::fs::read_to_string(&path).expect("read"), DCDC);
    assert!(has_block(&app, &path, "Power In"));
    assert!(!app.document_state.block_diagrams.editors[&path].is_dirty());
}

#[test]
fn a_restored_file_that_does_not_parse_drops_the_diagram_instead_of_overwriting_it() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (sha, path) = two_revisions(dir.path(), "not a block diagram\n", DCDC);
    let mut app = app_showing(dir.path(), &path);
    assert!(
        app.document_state
            .block_diagrams
            .editors
            .contains_key(&path)
    );

    restore(&mut app, &sha);

    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        "not a block diagram\n",
        "the restored bytes stay as they are"
    );
    assert!(
        !app.document_state
            .block_diagrams
            .editors
            .contains_key(&path),
        "no old diagram is left for a save to write back"
    );
    assert!(app.document_state.tabs.iter().all(|tab| tab.path != path));
    assert!(app.document_view.error_notice.is_some());
    assert!(!app.document_state.is_document_dirty(&path));
}
