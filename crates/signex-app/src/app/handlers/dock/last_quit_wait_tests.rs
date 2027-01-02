//! The quit's last wait before the main window closes (#4567). The window
//! stays usable in it: an edit made then is asked about, and a quit called
//! off there has given nothing up. The task a quit returns is that wait, not
//! run yet, so what a test does before it settles the task happens in it.

use std::path::{Path, PathBuf};

use crate::app::agent::journal::Journal;
use crate::app::agent::journal::tests_support::hold_line;
use crate::app::{Message, PreferencesMsg, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::autosave::{AutosaveMsg, sidecar};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::library::import_dialog::ImportDialogState;
use crate::panels::{DrawingFieldId, PanelMsg};
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

use super::quit_prompt_mark_tests::{
    booted_with_a_sheet_open, discard_all, edit_then_quit, panel, quit,
};

fn cancel() -> Message {
    Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::Cancel))
}

/// Type a width for the selected rectangle and stay in the box.
fn type_a_width(app: &mut Signex, width: &str) {
    let typing = PanelMsg::DrawingFieldTyping(DrawingFieldId::RectWidth, width.into());
    let _ = app.update(panel(typing));
}

fn assert_the_quit_asks_about(driver: &TaskDriver, app: &Signex, path: &Path) {
    assert!(!driver.has_exited(), "the quit exited and lost the edit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm is up");
    assert_eq!(confirm.dirty_paths, [path]);
}

/// Cancel in the Exit confirm: it is gone and the app stays open.
fn call_the_quit_off(driver: &mut TaskDriver, app: &mut Signex) {
    driver.send(app, cancel()).expect("Cancel settled");
    assert!(app.ui_state.app_quit_confirm.is_none());
    assert!(!driver.has_exited(), "Signex stays open");
}

#[test]
fn an_edit_in_the_last_wait_is_asked_about() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    let last_wait = app.update(quit());
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "fixture: nothing unsaved"
    );

    type_a_width(&mut app, "45");
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");

    assert_the_quit_asks_about(&driver, &app, &path);
}

#[test]
fn a_quit_with_nothing_changed_exits_without_a_question() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, _path) = booted_with_a_sheet_open(dir.path());

    driver.send(&mut app, quit()).expect("the quit settled");

    assert!(driver.has_exited());
    assert!(app.ui_state.app_quit_confirm.is_none(), "nothing asked");
    assert_eq!(driver.cancelled_quits(), 0);
}

/// Each further edit is asked about once; with none the quit exits.
#[test]
fn a_repeated_edit_asks_again_and_an_answered_one_does_not() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    edit_then_quit(&mut driver, &mut app, &path);

    for width in ["45", "55"] {
        let last_wait = app.update(discard_all());
        assert!(app.ui_state.app_quit_confirm.is_none(), "answered");
        type_a_width(&mut app, width);
        driver
            .settle(&mut app, last_wait)
            .expect("the quit settled");
        assert_the_quit_asks_about(&driver, &app, &path);
    }

    let last_wait = app.update(discard_all());
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");
    assert!(driver.has_exited(), "no edit since: Discard All exits");
    assert!(app.ui_state.app_quit_confirm.is_none());
}

/// A second quit request waits with the first: it opens no prompt for what
/// was just discarded and does not cut the wait short.
#[test]
fn a_second_quit_in_the_last_wait_changes_nothing() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    edit_then_quit(&mut driver, &mut app, &path);
    let last_wait = app.update(discard_all());

    driver.send(&mut app, quit()).expect("the quit settled");

    assert!(app.ui_state.app_quit_confirm.is_none(), "asked again");
    assert!(!driver.has_exited(), "the first quit still waits");
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");
    assert!(driver.has_exited());
    assert!(app.ui_state.app_quit_confirm.is_none());
}

/// The recovery copy of discarded work goes only when the quit does: a quit
/// called off after Discard All leaves it, as the work is still open.
#[test]
fn a_quit_called_off_after_discard_all_keeps_the_recovery_copy() {
    let _root = IsolatedConfigRoot::new();
    let (dir, recovery) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    (app.document_state.autosave).set_dir(Some(recovery.path().to_path_buf()));
    app.ui_state.autosave_enabled = true;
    edit_then_quit(&mut driver, &mut app, &path);
    let tick = Message::Autosave(AutosaveMsg::Ticked);
    driver.send(&mut app, tick).expect("the tick settled");
    let copy = sidecar::sidecar_path(recovery.path(), &path);
    assert!(copy.exists(), "fixture: the tick wrote a copy");

    let last_wait = app.update(discard_all());
    type_a_width(&mut app, "45");
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");
    assert_the_quit_asks_about(&driver, &app, &path);
    call_the_quit_off(&mut driver, &mut app);

    assert!(copy.exists(), "the work is still unsaved");
    driver.send(&mut app, quit()).expect("the quit asked");
    driver
        .send(&mut app, discard_all())
        .expect("the quit settled");
    assert!(driver.has_exited());
    assert!(!copy.exists(), "the next start would offer it");
}

/// A tick already queued when the quit became final writes no copy of the
/// work just discarded; the next start would offer it.
#[test]
fn a_tick_after_the_quit_is_final_writes_no_copy() {
    let _root = IsolatedConfigRoot::new();
    let (dir, recovery) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    (app.document_state.autosave).set_dir(Some(recovery.path().to_path_buf()));
    app.ui_state.autosave_enabled = true;
    edit_then_quit(&mut driver, &mut app, &path);
    driver
        .send(&mut app, discard_all())
        .expect("the quit settled");
    assert!(app.ui_state.quit_end.is_final(), "fixture: final");
    assert!(
        app.document_state.is_document_dirty(&path),
        "fixture: a tick would copy it"
    );

    // A new driver: the first one runs nothing after the exit.
    let tick = Message::Autosave(AutosaveMsg::Ticked);
    (TaskDriver::new().send(&mut app, tick)).expect("the tick settled");

    assert!(!sidecar::sidecar_path(recovery.path(), &path).exists());
}

/// The folder of the Import Library dialog's preview.
fn preview_folder(app: &Signex) -> Option<PathBuf> {
    let dialog = app.library.import_dialog.as_deref()?;
    dialog.preview_dir.clone()
}

#[test]
fn a_quit_called_off_in_the_last_wait_keeps_the_journal_queue_and_the_import_preview() {
    let _root = IsolatedConfigRoot::new();
    let (dir, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    hold_line(&mut app, project.path(), Journal::Edits, "{}".to_string());
    let lists_projects = app.agent.lists_projects;
    let preview = dir.path().join("preview");
    std::fs::create_dir(&preview).unwrap();
    app.library.import_dialog = Some(Box::new(ImportDialogState {
        preview_dir: Some(preview.clone()),
        ..ImportDialogState::new()
    }));

    let last_wait = app.update(quit());
    type_a_width(&mut app, "45");
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");
    assert_the_quit_asks_about(&driver, &app, &path);
    call_the_quit_off(&mut driver, &mut app);

    assert_eq!(app.agent.journal.outstanding(), 1, "the line is queued");
    assert_eq!(app.agent.lists_projects, lists_projects);
    assert_eq!(preview_folder(&app).as_deref(), Some(preview.as_path()));
    assert!(preview.is_dir(), "the preview is still there to import");
}

/// Library rows that still await an update are named while the window that
/// shows Messages is open, and once.
#[test]
fn owed_library_updates_are_named_before_the_window_closes() {
    const NAMED: &str = "Quit with rows still awaiting an update from: Opamp";
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, _path) = booted_with_a_sheet_open(dir.path());
    let owing = dir.path().join("Opamp.snxsym");
    (app.library.owed_cascades).set(&owing, &[uuid::Uuid::now_v7()]);
    let lines = OwnLines::begin();

    let last_wait = app.update(quit());

    assert!(app.ui_state.main_window_opened);
    assert_eq!(lines.count(NAMED), 1, "named with the window open");
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");
    assert!(driver.has_exited());
    assert_eq!(lines.count(NAMED), 1, "named once");
}

/// A file that comes to owe an update in the last wait is named too.
#[test]
fn an_update_owed_since_the_last_wait_began_is_named_too() {
    const NAMED: &str = "Quit with rows still awaiting an update from: ";
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, _path) = booted_with_a_sheet_open(dir.path());
    let owe = |app: &mut Signex, file: &str| {
        let owing = dir.path().join(file);
        (app.library.owed_cascades).set(&owing, &[uuid::Uuid::now_v7()]);
    };
    owe(&mut app, "Opamp.snxsym");
    let lines = OwnLines::begin();

    let last_wait = app.update(quit());
    assert_eq!(lines.count(NAMED), 1, "fixture: Opamp is named");
    owe(&mut app, "Timer.snxsym");
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");

    assert!(driver.has_exited());
    assert!(lines.said(&format!("{NAMED}Opamp, Timer")));
    assert_eq!(lines.count(NAMED), 2);
}

/// With another window open the quit closes it with the main window, so no
/// edit can be made while the last writes end.
#[test]
fn the_quit_closes_every_window_before_it_exits() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, _path) = booted_with_a_sheet_open(dir.path());
    let open = Message::Preferences(PreferencesMsg::Open);
    driver.send(&mut app, open).expect("Preferences opened");
    let mut open_windows: Vec<_> = app.ui_state.windows.keys().copied().collect();
    assert!(!open_windows.is_empty(), "fixture: a window of its own");
    open_windows.extend(app.ui_state.main_window_id);

    let mut closed = Vec::new();
    let mut step = app.update(quit());
    while !driver.has_exited() {
        let messages = driver.outputs(step).expect("the quit goes on");
        assert!(
            !messages.is_empty() || driver.has_exited(),
            "the quit stopped"
        );
        closed.extend(messages.iter().filter_map(|message| match message {
            Message::Window(WindowMsg::SecondaryWindowClosed(id)) => Some(*id),
            _ => None,
        }));
        step = iced::Task::batch(messages.into_iter().map(|message| app.update(message)));
    }

    for window in open_windows {
        assert!(closed.contains(&window), "{window:?} stayed open");
    }
    assert!(app.ui_state.preferences_open, "its closing changed nothing");
}
