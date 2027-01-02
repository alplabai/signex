//! #2651 — Save As re-keys the active schematic onto the new path, and a
//! panic while it runs leaves the engine where it was (ADR-0006).

use std::path::{Path, PathBuf};

use super::save_async_tests::{empty_board, save_ended};
use crate::app::state::{RememberedPageSetup, WindowKind};
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::persist::{ContentHash, DocumentSaveDone, SaveOutcome};

/// An active, dirty schematic tab at `dir/a.snxsch` with a remembered page
/// setup. Returns the app, the old and the new path, and the revision.
fn app_with_dirty_sheet(dir: &Path) -> (Signex, PathBuf, PathBuf, u64) {
    let (mut app, _boot) = Signex::new();
    let from = dir.join("a.snxsch");
    let to = dir.join("b.snxsch");
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        ..Default::default()
    };
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.set_path(Some(from.clone()));
    let revision = engine.revision();
    app.document_state.engines.insert(from.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "a".to_string(),
        path: from.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(from.clone());
    app.document_state.mark_document_dirty(&from);
    app.document_view.page_setup_memory.insert(
        from.clone(),
        RememberedPageSetup::capture(&signex_output::PdfOptions::default()),
    );
    (app, from, to, revision)
}

/// The end of the write of a copy of `from`, as it was at `revision`, to `to`.
fn copy_ended(
    app: &Signex,
    (from, to): (&Path, &Path),
    revision: u64,
    result: Result<SaveOutcome, String>,
) -> Message {
    let done = DocumentSaveDone {
        path: to.to_path_buf(),
        revision,
        save_as_from: Some(from.to_path_buf()),
        bytes: std::sync::Arc::new(b"saved".to_vec()),
        sequence: 0,
        result,
        recovery_hold: None,
    };
    save_ended(app, done)
}

fn active_tab(app: &Signex) -> &TabInfo {
    &app.document_state.tabs[app.document_state.active_tab]
}

#[test]
fn a_save_as_rekey_moves_engine_tab_dirty_mark_and_windows_together() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from, to, revision) = app_with_dirty_sheet(dir.path());
    // An undocked window shows the sheet, so the completion runs in it.
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.windows.insert(
        window,
        WindowKind::UndockedTab {
            path: from.clone(),
            title: "a".into(),
        },
    );
    app.interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::new());

    let _ = app.update(save_ended(
        &app,
        DocumentSaveDone {
            path: to.clone(),
            revision,
            save_as_from: Some(from.clone()),
            bytes: std::sync::Arc::new(b"saved".to_vec()),
            sequence: 0,
            result: Ok(SaveOutcome::Written),
            recovery_hold: None,
        },
    ));

    let engines = &app.document_state.engines;
    assert!(
        !engines.contains_key(&from),
        "no engine is left at the old path"
    );
    assert_eq!(engines.get(&to).and_then(|e| e.path()), Some(to.as_path()));
    assert_eq!(active_tab(&app).path, to);
    assert_eq!(active_tab(&app).title, "b");
    assert!(!app.document_state.is_document_dirty(&from));
    assert!(
        !app.document_state.is_document_dirty(&to),
        "the written revision is the saved one"
    );
    assert!(app.ui_state.windows.values().all(|kind| matches!(
        kind,
        WindowKind::UndockedTab { path, .. } if *path == to
    )));
    assert!(app.document_view.page_setup_memory.contains_key(&to));
    assert!(!app.document_view.page_setup_memory.contains_key(&from));
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(to.as_path())
    );
}

#[test]
fn a_superseded_save_as_neither_rekeys_nor_marks_clean() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from, to, revision) = app_with_dirty_sheet(dir.path());
    let done = DocumentSaveDone {
        path: to.clone(),
        revision,
        save_as_from: Some(from.clone()),
        bytes: std::sync::Arc::new(b"saved".to_vec()),
        sequence: 0,
        result: Ok(SaveOutcome::Superseded),
        recovery_hold: None,
    };

    let _ = app.update(save_ended(&app, done));

    assert_eq!(active_tab(&app).path, from);
    assert!(!app.document_state.engines.contains_key(&to));
    assert!(app.document_state.is_document_dirty(&from));
    assert!(app.document_view.error_notice.is_some());
}

#[test]
fn a_panicking_save_as_keeps_the_engine_at_its_old_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from, to, _revision) = app_with_dirty_sheet(dir.path());

    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        app.rekey_active_schematic(to.clone(), |_| panic!("injected"))
    }));

    assert!(unwound.is_err(), "the injected panic must reach the caller");
    let engines = &app.document_state.engines;
    assert_eq!(
        engines.get(&from).and_then(|e| e.path()),
        Some(from.as_path()),
        "the engine stays in the map at its old path"
    );
    assert!(!engines.contains_key(&to), "no engine exists at the target");
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(from.as_path())
    );
    assert_eq!(active_tab(&app).path, from);
    assert_eq!(active_tab(&app).title, "a");
    assert!(app.document_state.is_document_dirty(&from));
}

/// A copy that was not written moves nothing: the document, its tab, its
/// mark, the version it is compared with and its page setup stay with the
/// old file.
#[test]
fn a_failed_save_as_leaves_the_sheet_unsaved_at_its_own_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from, to, revision) = app_with_dirty_sheet(dir.path());
    let known = ContentHash::of(b"as it was read");
    (app.document_state.document_saves).set_baseline(from.clone(), known);

    let ended = copy_ended(&app, (&from, &to), revision, Err("disk full".into()));
    let _ = app.update(ended);

    let docs = &app.document_state;
    assert!(!docs.engines.contains_key(&to));
    assert_eq!(docs.engines[&from].path(), Some(from.as_path()));
    assert_eq!(docs.engines[&from].revision(), revision);
    assert_eq!(active_tab(&app).path, from);
    assert_eq!(active_tab(&app).title, "a");
    assert_eq!(docs.active_path.as_deref(), Some(from.as_path()));
    assert!(docs.is_document_dirty(&from) && !docs.is_document_dirty(&to));
    assert_eq!(docs.document_saves.baseline(&from), Some(known));
    assert!(app.document_view.page_setup_memory.contains_key(&from));
    assert!(!app.document_view.page_setup_memory.contains_key(&to));
    assert!(app.document_view.error_notice.is_some());
}

/// The edit made while the copy was written is in no file yet.
#[test]
fn a_sheet_edited_during_its_save_as_is_unsaved_in_the_copy() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, from, to, revision) = app_with_dirty_sheet(dir.path());
    let typed = signex_engine::Command::SetTitleBlockField {
        key: "drawn_by".into(),
        value: "X".into(),
    };
    let landed = app.document_state.land_typed_value(&from, typed);
    assert_eq!(landed.dropped, None);
    assert_ne!(app.document_state.engines[&from].revision(), revision);

    let ended = copy_ended(&app, (&from, &to), revision, Ok(SaveOutcome::Written));
    let _ = app.update(ended);

    let docs = &app.document_state;
    assert!(docs.engines.contains_key(&to) && !docs.engines.contains_key(&from));
    assert_eq!(docs.active_path.as_deref(), Some(to.as_path()));
    assert!(docs.is_document_dirty(&to) && !docs.is_document_dirty(&from));
    assert!(!docs.engines[&to].is_at_save_point());
}

/// A board whose copy was not written keeps its path, its mark and the
/// version it is compared with.
#[test]
fn a_failed_save_as_leaves_the_board_unsaved_at_its_own_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _boot) = Signex::new();
    let (from, to) = (dir.path().join("a.snxpcb"), dir.path().join("b.snxpcb"));
    let engine = signex_engine::pcb::BoardEngine::new(empty_board(), 1);
    (app.document_state)
        .push_pcb_tab("a".into(), from.clone(), None, engine)
        .expect("the path holds no board");
    app.document_state.mark_document_dirty(&from);
    let known = ContentHash::of(b"as it was read");
    (app.document_state.document_saves).set_baseline(from.clone(), known);

    let ended = copy_ended(&app, (&from, &to), 1, Err("disk full".into()));
    let _ = app.update(ended);

    let docs = &app.document_state;
    assert!(docs.holds_pcb(&from) && !docs.holds_pcb(&to));
    assert!(docs.is_document_dirty(&from) && !docs.is_document_dirty(&to));
    assert_eq!(docs.document_saves.baseline(&from), Some(known));
}
