//! The revisions a consent ticket hashes (ADR-0008 D7, D10): every content
//! change moves them, whichever path makes it, none comes back, and opening
//! or closing a document moves nothing.

use std::path::{Path, PathBuf};

use signex_commands::admission::RuleId;

use crate::app::{FootprintDocument, Signex, SymbolDocument};

fn footprint_doc(path: &Path) -> FootprintDocument {
    let file = signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
    FootprintDocument::new(path.to_path_buf(), file)
}

fn symbol_doc(path: &Path) -> SymbolDocument {
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
    SymbolDocument::new(path.to_path_buf(), file)
}

/// A fresh app with the footprint editor `consent.snxfpt` opened: a
/// document of no project.
fn with_footprint_editor() -> (Signex, PathBuf) {
    let (mut app, _task) = Signex::new();
    let path = PathBuf::from("consent.snxfpt");
    let editor = footprint_doc(&path);
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.note_document_opened(&path);
    (app, path)
}

/// The revision of `path` among the documents of no project, as a ticket
/// would hash it now.
fn revision_of(app: &mut Signex, path: &Path) -> Option<u64> {
    app.document_state.track_document_revisions();
    let footprint = app.document_state.footprint_revisions(None);
    footprint
        .into_iter()
        .find(|(document, _)| document == path)
        .map(|(_, revision)| revision)
}

fn footprint_editor<'a>(app: &'a mut Signex, path: &Path) -> &'a mut FootprintDocument {
    app.document_state
        .footprint_editors
        .get_mut(path)
        .expect("open")
}

/// Opening a draft is no change, and neither is closing it: the footprint
/// is the same before, while it is open, and after.
#[test]
fn opening_and_closing_a_draft_move_no_revision() {
    let (mut app, _task) = Signex::new();
    let before = app.document_state.footprint_revisions(None);
    let path = PathBuf::from("consent.snxfpt");
    app.document_state
        .footprint_editors
        .insert(path.clone(), footprint_doc(&path));
    app.document_state.note_document_opened(&path);
    app.document_state.track_document_revisions();
    assert_eq!(
        app.document_state.footprint_revisions(None),
        before,
        "opened"
    );
    app.document_state.footprint_editors.remove(&path);
    app.document_state.track_document_revisions();
    assert_eq!(
        app.document_state.footprint_revisions(None),
        before,
        "closed"
    );
}

/// A library draft marks itself dirty without the workspace's funnel: the
/// tracker still turns it into a change of the document, and a close keeps
/// that revision.
#[test]
fn a_draft_marked_dirty_by_its_editor_moves_its_revision_and_keeps_it_closed() {
    let (mut app, path) = with_footprint_editor();
    assert_eq!(revision_of(&mut app, &path), None, "never changed");
    footprint_editor(&mut app, &path).mark_dirty();
    let edited = revision_of(&mut app, &path);
    assert!(edited.is_some(), "changed");
    app.document_state.footprint_editors.remove(&path);
    assert_eq!(
        revision_of(&mut app, &path),
        edited,
        "a close moves nothing"
    );
}

/// A save clears the flag but changes nothing: the revision stays. The edit
/// after it moves it again, to a value it never had.
#[test]
fn a_save_keeps_the_revision_and_the_next_edit_moves_it_on() {
    let (mut app, path) = with_footprint_editor();
    footprint_editor(&mut app, &path).mark_dirty();
    let edited = revision_of(&mut app, &path);

    app.document_state.mark_document_clean(&path);
    assert_eq!(revision_of(&mut app, &path), edited, "a save is no change");

    footprint_editor(&mut app, &path).mark_dirty();
    let again = revision_of(&mut app, &path);
    assert!(again > edited, "never an old value");
}

/// An undo of a footprint draft changes it.
#[test]
fn a_footprint_undo_moves_the_drafts_revision() {
    let (mut app, path) = with_footprint_editor();
    let editor = footprint_editor(&mut app, &path);
    editor.push_history();
    editor.mark_dirty();
    let edited = editor.draft.revision();
    assert!(editor.undo(), "a step to undo");
    assert_ne!(editor.draft.revision(), edited);
}

/// A rejected edit put back changes the draft again.
#[test]
fn a_rejected_edit_given_back_moves_the_drafts_revision() {
    let (mut app, path) = with_footprint_editor();
    let editor = footprint_editor(&mut app, &path);
    let point = editor.draft.history.point();
    editor.mark_dirty();
    let edited = editor.draft.revision();
    editor.draft.give_back_rejected_edit(point, false);
    assert_ne!(editor.draft.revision(), edited);
}

/// A symbol draft's own edit moves its revision.
#[test]
fn a_symbol_edit_moves_the_drafts_revision() {
    let mut doc = symbol_doc(Path::new("consent.snxsym"));
    let read = doc.draft.revision();
    doc.draft.mark_dirty();
    assert_ne!(doc.draft.revision(), read);
}

/// A symbol draft's undo moves its revision.
#[test]
fn a_symbol_undo_moves_the_drafts_revision() {
    let mut doc = symbol_doc(Path::new("consent.snxsym"));
    let before = doc.snapshot();
    doc.commit_history(before);
    let stepped = doc.draft.revision();
    assert!(doc.undo(), "a step to undo");
    assert_ne!(doc.draft.revision(), stepped);
}

/// D6, D7: with no ceiling the person's answer is denied like any call, and
/// nothing is recorded.
#[test]
fn no_ceiling_denies_the_answer() {
    let (mut app, _task) = Signex::new();
    let person = app.window_subject();
    app.document_state.admission.forget_membership();
    let answered = app.document_state.record_answer(7, &person, true);
    assert_eq!(answered, Err(RuleId::NoCeiling));
}

/// The revision of the document at `path`, whatever project it is in, with
/// every change made so far noted.
fn revision_at(app: &mut Signex, path: &Path) -> Option<u64> {
    app.document_state.track_document_revisions();
    let revisions = &app.document_state.dirty_docs.revisions;
    revisions.get(path).map(|(_, revision)| *revision)
}

/// Replace All in the project, as the Find & Replace panel runs it.
fn replace_in_project(app: &mut Signex, query: &str, replacement: &str) {
    use crate::app::Message;
    use crate::find_replace::{FindReplaceMsg, FindScope};
    app.ui_state.find_replace.options = signex_engine::MatchOptions::SUBSTRING;
    for msg in [
        FindReplaceMsg::ScopeChanged(FindScope::Project),
        FindReplaceMsg::QueryChanged(query.into()),
    ] {
        let _ = app.update(Message::FindReplaceMsg(msg));
    }
    app.run_project_scan_blocking();
    let changed = FindReplaceMsg::ReplacementChanged(replacement.into());
    let _ = app.update(Message::FindReplaceMsg(changed));
    let matches = app.ui_state.find_replace.matches.clone();
    app.run_project_replace_blocking(matches);
}

/// #3791: an engine that fails to install behind a tab drops the stale one;
/// that drop is a change, so a waiting ticket goes stale.
#[test]
fn a_failed_install_behind_a_tab_moves_the_revision() {
    let (mut app, _task) = Signex::new();
    let path = PathBuf::from("consent-install.snxsch");
    let sheet = signex_types::schematic::SchematicSheet::default();
    let engine = signex_engine::Engine::new_with_path(sheet, Some(path.clone())).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.note_document_opened(&path);
    let before = revision_at(&mut app, &path);

    let failed = Err(signex_engine::EngineError::MissingPath);
    let install = app.document_state.replace_engine_at(&path, failed);

    assert!(!install.installed);
    assert!(!app.document_state.engines.contains_key(&path), "dropped");
    assert_ne!(revision_at(&mut app, &path), before);
}

/// A project-wide Replace on a closed sheet installs a tabless engine that
/// already holds the edit: the tracker takes the new engine for a change.
#[test]
fn a_replace_on_a_closed_sheet_moves_its_revision() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, _top, child) =
        crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk(&dir);
    assert!(!app.document_state.engines.contains_key(&child), "closed");
    let before = revision_at(&mut app, &child);

    replace_in_project(&mut app, "child_net", "X");

    assert!(app.document_state.engines.contains_key(&child), "tabless");
    assert_ne!(revision_at(&mut app, &child), before);
}

/// `app` with the draft at `path` in a tab, opened from its file.
fn open_draft_tab(app: &mut Signex, path: &Path, kind: crate::app::TabKind) -> usize {
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "draft".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    app.document_state.note_document_opened(path);
    app.document_state.tabs.len() - 1
}

/// A History restore or a Reload of a footprint installs a new draft read
/// from disk: a change, whether or not the old one was ever edited.
fn footprint_restore_moves_the_revision(edited: bool) {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, _task) = Signex::new();
    let path = dir.path().join("back.snxfpt");
    let editor = footprint_doc(&path);
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    let kind = crate::app::TabKind::FootprintEditor(path.clone());
    let idx = open_draft_tab(&mut app, &path, kind);
    if edited {
        footprint_editor(&mut app, &path).mark_dirty();
    }
    let before = revision_at(&mut app, &path);

    let file =
        signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("Back"));
    let restored = crate::app::restore_job::RestoreJobDocument::Footprint(Box::new(file));
    let _task = app.apply_reloaded(idx, Ok(restored), None);

    assert_ne!(revision_at(&mut app, &path), before);
}

#[test]
fn a_footprint_restore_moves_the_revision() {
    footprint_restore_moves_the_revision(true);
}

#[test]
fn a_footprint_restore_over_an_unedited_draft_moves_the_revision() {
    footprint_restore_moves_the_revision(false);
}

/// The symbol branch of the restore: a new draft at the path is a change.
fn symbol_restore_moves_the_revision(edited: bool) {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, _task) = Signex::new();
    let path = dir.path().join("back.snxsym");
    app.document_state
        .symbol_editors
        .insert(path.clone(), symbol_doc(&path));
    let kind = crate::app::TabKind::SymbolEditor(path.clone());
    let idx = open_draft_tab(&mut app, &path, kind);
    if edited {
        app.document_state.mark_document_dirty(&path);
    }
    let before = revision_at(&mut app, &path);

    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("Back"));
    let restored = crate::app::restore_job::RestoreJobDocument::Symbol(Box::new(file));
    let _task = app.apply_reloaded(idx, Ok(restored), None);

    assert_ne!(revision_at(&mut app, &path), before);
}

#[test]
fn a_symbol_restore_moves_the_revision() {
    symbol_restore_moves_the_revision(true);
}

#[test]
fn a_symbol_restore_over_an_unedited_draft_moves_the_revision() {
    symbol_restore_moves_the_revision(false);
}
