//! #3082: after a save refused because the notebook file changed on disk,
//! the File Changed on Disk card offers Overwrite and Reload from disk; the
//! disk poll reads a clean notebook again and raises the card, once, for
//! one with unsaved text. Reload drops the unsaved text only once the file
//! was read, and Save All names the notebook's own reason.

use std::path::Path;

use super::NotebookMsg;
use super::tests::{NOTEBOOK, app_with_notebook, body, is_dirty, notebook_file, send};
use crate::app::state::{NoticeAction, ProjectId};
use crate::app::{Message, OverlayMsg, Signex};

fn typed(app: &mut Signex, id: ProjectId) {
    send(
        app,
        NotebookMsg::TextActed {
            project_id: id,
            action: super::edit::typed('x'),
        },
    );
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

fn choose(app: &mut Signex, choice: OverlayMsg) {
    let task = app.update(Message::Overlay(choice));
    settle(app, task);
}

/// The File Changed on Disk card is up for `path`.
fn card_for(app: &Signex, path: &Path) -> bool {
    matches!(
        app.document_view.error_notice.as_ref().and_then(|n| n.action.as_ref()),
        Some(NoticeAction::DiskChanged { path: card, .. }) if card == path
    )
}

/// The other program's version of the notebook.
fn theirs() -> String {
    NOTEBOOK.replace("Power stage", "Charger")
}

/// A notebook typed in, its file then written by something else, and a
/// Save refused for it.
fn refused_save(dir: &Path) -> (Signex, ProjectId) {
    let (mut app, id) = app_with_notebook(dir, NOTEBOOK);
    typed(&mut app, id);
    std::fs::write(notebook_file(dir), theirs()).unwrap();
    send(&mut app, NotebookMsg::SavePressed { project_id: id });
    (app, id)
}

#[test]
fn a_refused_save_raises_the_file_changed_card() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = refused_save(dir.path());
    let path = notebook_file(dir.path());
    assert!(card_for(&app, &path), "the card asks");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs());
    assert!(is_dirty(&app, id));
}

#[test]
fn reload_from_disk_reads_the_file_and_a_save_then_works() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = refused_save(dir.path());
    let path = notebook_file(dir.path());
    choose(&mut app, OverlayMsg::DiskConflictReloadChosen);
    assert!(body(&app, id).contains("Charger"), "{}", body(&app, id));
    assert!(!is_dirty(&app, id), "clean after the reload");
    // The way out the issue found closed: an edit now saves.
    typed(&mut app, id);
    send(&mut app, NotebookMsg::SavePressed { project_id: id });
    assert!(!is_dirty(&app, id), "saved");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("Charger") && saved.contains('x'), "{saved}");
}

/// #3748 (app-tabs-1-10): Reload from disk parses the file's text once:
/// the document its check opened is the one that lands.
#[test]
fn reload_from_disk_parses_the_file_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = refused_save(dir.path());
    super::open::TEXTS_OPENED.with(|opened| opened.set(0));
    choose(&mut app, OverlayMsg::DiskConflictReloadChosen);
    assert_eq!(super::open::TEXTS_OPENED.with(std::cell::Cell::get), 1);
    assert!(body(&app, id).contains("Charger"), "{}", body(&app, id));
    assert!(!is_dirty(&app, id), "clean after the reload");
    let doc = &app.document_state.notebooks[&id];
    assert_eq!(doc.disk_text.as_deref(), Some(theirs().as_str()));
    let unread = signex_notebook::NotebookSources::new(super::open::MAIN_FILE, Vec::new());
    assert_ne!(doc.sources, unread, "the read's sources land too");
}

#[test]
fn overwrite_writes_the_text_as_typed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = refused_save(dir.path());
    let typed_body = body(&app, id);
    choose(&mut app, OverlayMsg::DiskConflictOverwriteChosen);
    let saved = std::fs::read_to_string(notebook_file(dir.path())).unwrap();
    assert!(saved.ends_with(&typed_body), "{saved}");
    assert!(!saved.contains("Charger"));
    assert!(!is_dirty(&app, id));
    assert!(app.document_state.notebooks[&id].save_error.is_none());
}

/// Reload keeps the unsaved text when the file is gone: nothing replaces it.
#[test]
fn reload_keeps_the_text_when_the_file_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = refused_save(dir.path());
    let before = body(&app, id);
    std::fs::remove_file(notebook_file(dir.path())).unwrap();
    choose(&mut app, OverlayMsg::DiskConflictReloadChosen);
    assert_eq!(body(&app, id), before);
    assert!(is_dirty(&app, id), "still unsaved");
}

/// Reload keeps the unsaved text when the file no longer opens as a
/// notebook.
#[test]
fn reload_keeps_the_text_when_the_file_does_not_open() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = refused_save(dir.path());
    let before = body(&app, id);
    std::fs::write(notebook_file(dir.path()), "+++\nformat = [\n").unwrap();
    choose(&mut app, OverlayMsg::DiskConflictReloadChosen);
    assert_eq!(body(&app, id), before);
    assert!(is_dirty(&app, id), "still unsaved");
}

#[test]
fn the_poll_reads_a_clean_notebook_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    std::fs::write(notebook_file(dir.path()), theirs()).unwrap();
    let poll = app.start_document_disk_poll();
    settle(&mut app, poll);
    assert!(body(&app, id).contains("Charger"), "{}", body(&app, id));
    assert!(app.document_view.error_notice.is_none(), "no card");
}

#[test]
fn the_poll_asks_once_for_an_unsaved_notebook() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    let path = notebook_file(dir.path());
    typed(&mut app, id);
    let before = body(&app, id);
    std::fs::write(&path, theirs()).unwrap();
    let poll = app.start_document_disk_poll();
    settle(&mut app, poll);
    assert!(card_for(&app, &path), "the card asks");
    assert_eq!(body(&app, id), before, "the text as typed stays");
    app.document_view.error_notice = None;
    let poll = app.start_document_disk_poll();
    settle(&mut app, poll);
    assert!(app.document_view.error_notice.is_none(), "asked once");
    // A further change asks again.
    std::fs::write(&path, NOTEBOOK.replace("Power stage", "Bench")).unwrap();
    let poll = app.start_document_disk_poll();
    settle(&mut app, poll);
    assert!(card_for(&app, &path), "asked for the new change");
}

/// Save All lists the notebook under its own save error, not the generic
/// reason.
#[test]
fn save_all_names_the_notebooks_own_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    let path = notebook_file(dir.path());
    typed(&mut app, id);
    std::fs::write(&path, theirs()).unwrap();
    let save = app.begin_save_all(
        "Save All",
        std::slice::from_ref(&path),
        &[],
        crate::app::contracts::SaveAllNext::Nothing,
    );
    settle(&mut app, save);
    assert!(is_dirty(&app, id), "not written");
    let notice = app.document_view.error_notice.as_ref().expect("a card");
    let said = notice.sentence_text(&app.ui_state.i18n);
    assert!(said.contains("changed on disk since it was read"), "{said}");
    assert!(!said.contains("changed while it was being saved"), "{said}");
}
