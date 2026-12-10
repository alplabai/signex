//! The revisions a consent ticket hashes (ADR-0008 D7, D10): every content
//! change moves them, whichever path makes it, and none comes back.

use std::path::{Path, PathBuf};

use crate::app::{FootprintDocument, Signex};

/// The footprint editor `path` alone, open in a fresh app: a document of no
/// project.
fn with_footprint_editor() -> (Signex, PathBuf) {
    let (mut app, _task) = Signex::new();
    let path = PathBuf::from("consent.snxfpt");
    let file = signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
    let editor = FootprintDocument::new(path.clone(), file);
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    (app, path)
}

fn revision_of(app: &Signex, path: &Path) -> Option<u64> {
    let footprint = app.document_state.footprint_revisions(None);
    let entry = footprint.iter().find(|(document, ..)| document == path);
    entry.and_then(|(_, held, _)| *held)
}

/// A library draft marks itself dirty without the workspace's funnel: its
/// own revision moves, and so does the footprint of its documents.
#[test]
fn a_draft_marked_dirty_by_its_editor_moves_its_revision() {
    let (mut app, path) = with_footprint_editor();
    let before = revision_of(&app, &path);
    assert!(before.is_some(), "the draft holds a revision");

    let editor = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("open");
    editor.mark_dirty();

    assert_ne!(revision_of(&app, &path), before);
}

/// A save clears the flag but changes nothing: the revision stays, so a save
/// alone never makes a ticket stale. The edit after it moves it again, to a
/// value it never had.
#[test]
fn a_save_keeps_the_revision_and_the_next_edit_moves_it_on() {
    let (mut app, path) = with_footprint_editor();
    let editor = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("open");
    editor.mark_dirty();
    let edited = revision_of(&app, &path);

    app.document_state.mark_document_clean(&path);
    assert_eq!(revision_of(&app, &path), edited, "a save is no change");

    let editor = app
        .document_state
        .footprint_editors
        .get_mut(&path)
        .expect("open");
    editor.mark_dirty();
    let again = revision_of(&app, &path);
    assert_ne!(again, edited);
    assert!(again > edited, "never an old value");
}
