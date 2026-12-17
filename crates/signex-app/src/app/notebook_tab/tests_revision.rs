//! The Design Notebook's revision (ADR-0008 D7, D10): what a consent ticket
//! hashes. Typing, typing back to the file, a reload from disk and a read
//! again after another program wrote the file each move it; opening the
//! notebook moves nothing.

use std::path::{Path, PathBuf};

use iced::widget::text_editor::{Action, Edit};

use super::NotebookMsg;
use super::tests::{NOTEBOOK, app_with_notebook, body, is_dirty, notebook_file, send};
use crate::app::state::ProjectId;
use crate::app::{Message, OverlayMsg, Signex};

fn act(app: &mut Signex, id: ProjectId, action: Action) {
    send(
        app,
        NotebookMsg::TextActed {
            project_id: id,
            action,
        },
    );
}

/// The notebook's revision among its project's documents, as a ticket would
/// hash it now; `None` while it never changed.
fn revision(app: &mut Signex, path: &Path) -> Option<u64> {
    let project = app.document_state.projects[0].path.clone();
    app.document_state.track_document_revisions();
    let footprint = app.document_state.footprint_revisions(Some(&project));
    footprint
        .into_iter()
        .find(|(document, _)| document == path)
        .map(|(_, revision)| revision)
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

/// The other program's version of the notebook.
fn theirs() -> String {
    NOTEBOOK.replace("Power stage", "Charger")
}

fn opened(dir: &Path) -> (Signex, ProjectId, PathBuf) {
    let (app, id) = app_with_notebook(dir, NOTEBOOK);
    (app, id, notebook_file(dir))
}

#[test]
fn opening_the_notebook_moves_no_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id, path) = opened(dir.path());
    assert_eq!(revision(&mut app, &path), None);
}

/// Typing changes the notebook, and typing it back to the file's text is a
/// change too: the revision moves on, never back.
#[test]
fn typing_and_typing_back_to_the_file_each_move_the_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, path) = opened(dir.path());
    act(&mut app, id, super::edit::typed('x'));
    assert!(is_dirty(&app, id));
    let typed = revision(&mut app, &path);
    assert!(typed.is_some(), "typing moved it");

    act(&mut app, id, Action::Edit(Edit::Backspace));
    assert!(!is_dirty(&app, id), "back to the file's text");
    let back = revision(&mut app, &path);
    assert!(back > typed, "{back:?} after {typed:?}");
}

/// Reload from disk replaces the typed text with the file's: a change.
#[test]
fn a_reload_from_disk_moves_the_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, path) = opened(dir.path());
    act(&mut app, id, super::edit::typed('x'));
    std::fs::write(&path, theirs()).unwrap();
    send(&mut app, NotebookMsg::SavePressed { project_id: id });
    let typed = revision(&mut app, &path);

    let task = app.update(Message::Overlay(OverlayMsg::DiskConflictReloadChosen));
    settle(&mut app, task);

    assert!(body(&app, id).contains("Charger"), "{}", body(&app, id));
    assert!(revision(&mut app, &path) > typed);
}

/// The disk poll reads a clean notebook again after another program wrote
/// it: the text it held is replaced, a change.
#[test]
fn reading_a_clean_notebook_again_after_an_outside_write_moves_the_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, path) = opened(dir.path());
    std::fs::write(&path, theirs()).unwrap();

    let poll = app.start_document_disk_poll();
    settle(&mut app, poll);

    assert!(body(&app, id).contains("Charger"), "{}", body(&app, id));
    assert!(revision(&mut app, &path).is_some(), "it changed");
}

/// A read again drops the text it held when it starts and brings the file's
/// in when it lands: each is a change, so a ticket asked while it runs goes
/// stale too.
#[test]
fn a_read_again_moves_the_revision_when_it_starts_and_when_it_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, path) = opened(dir.path());
    std::fs::write(&path, theirs()).unwrap();

    let read = app.reread_clean_notebook(&path).expect("read again");
    let started = revision(&mut app, &path);
    assert!(started.is_some(), "dropping the held text moved it");
    settle(&mut app, read);

    assert!(body(&app, id).contains("Charger"), "{}", body(&app, id));
    assert!(revision(&mut app, &path) > started, "landing moved it");
}
