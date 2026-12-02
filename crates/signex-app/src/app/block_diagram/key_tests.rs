//! #3053 — what a diagram's document key routes: the window's Undo and Redo,
//! and the refusal of a save while a History restore of the file runs.

use std::path::{Path, PathBuf};

use super::refusal::Refusal;
use super::{BlockDiagramMsg, TabEvent};
use crate::app::command::project_name_tests::project_app;
use crate::app::document::{DocumentKey, UndoTarget};
use crate::app::{Message, Signex};
use crate::task_driver::TaskDriver;

fn send(app: &mut Signex, path: &Path, event: TabEvent) {
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }));
    TaskDriver::new().settle(app, task).expect("settles");
}

fn app_with_edited_diagram() -> (Signex, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let _ = app.update(Message::from(BlockDiagramMsg::NewRequested));
    let path = dir.path().join("ProjectA.snxblk");
    send(&mut app, &path, TabEvent::AddBlockPressed);
    (app, path, dir)
}

#[test]
fn undo_and_redo_reach_the_diagram_through_its_key() {
    let (mut app, path, _dir) = app_with_edited_diagram();

    let target = app.undo_target(None);
    assert_eq!(
        target,
        UndoTarget::Document(DocumentKey::BlockDiagram(path.clone()))
    );
    assert_eq!(app.undo_availability(&target), (true, false));

    assert!(app.step_undo_target(&target, true));
    assert_eq!(app.undo_availability(&target), (false, true));
    assert!(
        app.document_state.block_diagrams.editors[&path]
            .diagram
            .blocks
            .is_empty()
    );

    assert!(app.step_undo_target(&target, false));
    assert_eq!(app.undo_availability(&target), (true, false));
    assert_eq!(
        app.document_state.block_diagrams.editors[&path]
            .diagram
            .blocks
            .len(),
        1
    );
}

#[test]
fn a_diagram_save_is_refused_while_a_restore_of_its_file_runs() {
    let (mut app, path, _dir) = app_with_edited_diagram();
    let generation = app.document_state.pending_restores.begin(path.clone());
    assert!(generation.is_some(), "the restore is running");

    let refused = app.begin_block_diagram_save(&path).err();

    assert!(matches!(refused, Some(Refusal::Restoring { .. })));
    assert!(!path.exists(), "nothing was written");
}
