//! #2651 — Save As re-keys the active schematic onto the new path, and a
//! panic while it runs leaves the engine where it was (ADR-0006).

use std::path::{Path, PathBuf};

use super::save_async_tests::{empty_board, save_ended};
use super::save_port_tests::{Scene, ctrl_s, edit, encoded, open_sheet, scene, with_tab};
use crate::app::handlers::menu::export::settle;
use crate::app::state::{RememberedPageSetup, WindowKind};
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::persist::{ContentHash, DiskDrift, DocumentSaveDone, SaveOutcome};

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

/// The sheet stays at its old file when its tab was switched or closed while
/// the copy was written, and is still compared with the version of that file
/// it knows (#4572). Only one that goes on in the copy lets go of it.
#[test]
fn a_sheet_that_stays_at_its_old_file_keeps_what_it_knows_of_it() {
    #[derive(Debug, PartialEq)]
    enum Meanwhile {
        Nothing,
        Switched,
        Closed,
    }
    for meanwhile in [Meanwhile::Nothing, Meanwhile::Switched, Meanwhile::Closed] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, from, to, revision) = app_with_dirty_sheet(dir.path());
        let known = ContentHash::of(b"as it was read");
        (app.document_state.document_saves).set_baseline(from.clone(), known);
        let other = dir.path().join("other.snxsch");
        open_sheet(&mut app, &other);
        with_tab(&mut app, &other);
        show(
            &mut app,
            if meanwhile == Meanwhile::Switched {
                1
            } else {
                0
            },
        );
        if meanwhile == Meanwhile::Closed {
            drop(app.close_tab_parking_dirty(0));
            assert!(app.document_state.tabs.iter().all(|tab| tab.path != from));
        }
        assert!(app.document_state.engines.contains_key(&from));

        let ended = copy_ended(&app, (&from, &to), revision, Ok(SaveOutcome::Written));
        let _ = app.update(ended);

        let docs = &app.document_state;
        let stays = meanwhile != Meanwhile::Nothing;
        assert_eq!(docs.engines.contains_key(&from), stays, "{meanwhile:?}");
        assert_eq!(docs.is_document_dirty(&from), stays, "{meanwhile:?}");
        let baseline = docs.document_saves.baseline(&from);
        assert_eq!(baseline, stays.then_some(known), "{meanwhile:?}");
    }
}

/// Bring the tab at `idx` to the front, as a click on it does.
fn show(app: &mut Signex, idx: usize) {
    app.document_state.active_tab = idx;
    app.sync_active_tab();
}

/// The edited sheet `a` of a project, whose Save As to `b` was written while
/// another tab was in front: it is still `a`, and in front again.
fn stayed_after_a_save_as() -> Scene {
    let mut s = scene();
    let (sheet, to) = (s.sheet.clone(), s.dir.path().join("b.snxsch"));
    with_tab(&mut s.app, &sheet);
    let other = s.dir.path().join("other.snxsch");
    open_sheet(&mut s.app, &other);
    with_tab(&mut s.app, &other);
    show(&mut s.app, 0);
    edit(&mut s.app, &sheet, 1);

    let copy = (s.app.save_active_document_as(&sheet, to.clone())).expect("it starts");
    show(&mut s.app, 1);
    settle(&mut s.app, copy);
    assert!(to.exists(), "the copy is written");
    assert!(s.is_dirty() && s.app.document_state.engines.contains_key(&sheet));
    show(&mut s.app, 0);
    assert_eq!(active_tab(&s.app).path, sheet);
    // The notice that the tab stayed is read and closed.
    s.app.document_view.error_notice = None;
    s
}

/// Nobody touched the old file, so the next Ctrl+S writes it (#4572).
#[test]
fn a_sheet_that_stayed_after_its_save_as_is_saved_to_its_own_file() {
    let mut s = stayed_after_a_save_as();
    let held = encoded(&s.app, &s.sheet);
    assert_ne!(s.on_disk(), held);
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    assert_eq!(s.app.document_state.document_saves.failure(&s.sheet), None);
    assert_eq!(s.on_disk(), held);
    assert!(!s.is_dirty());
}

/// The old file was deleted meanwhile: the save asks, as for any sheet.
#[test]
fn a_sheet_that_stayed_after_its_save_as_is_not_written_over_a_deletion() {
    let mut s = stayed_after_a_save_as();
    std::fs::remove_file(&s.sheet).expect("an outside delete");
    let task = ctrl_s(&mut s.app);
    settle(&mut s.app, task);

    assert!(!s.sheet.exists(), "not re-created unasked");
    assert!(s.is_dirty());
    let failure = s.app.document_state.document_saves.failure(&s.sheet);
    let failure = failure.expect("the card's reason");
    assert!(
        failure.ends_with(DiskDrift::Missing.describe()),
        "{failure}"
    );
}
