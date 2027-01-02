//! The main window stays usable while a quit waits for the keyboard
//! shortcuts write: when the write saves, an edit made during the wait opens
//! the Exit confirm again instead of being lost on exit (#3991). What was
//! unsaved and unchanged since the wait started is not asked about again, so
//! Discard All does not loop.

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::{
    Message, PreferencesMsg, ProjectCloseChoice, ProjectMsg, Signex, TabInfo, TabKind, WindowMsg,
};
use crate::autosave::{AutosaveMsg, sidecar};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::dock::DockMessage;
use crate::panels::{DrawingFieldId, PanelMsg};
use crate::preferences::PrefMsg;
use crate::task_driver::TaskDriver;
use signex_types::schematic::{
    FillType, Point, SchDrawing, SchematicSheet, SelectedItem, SelectedKind,
};

fn pref(msg: PrefMsg) -> Message {
    Message::Preferences(PreferencesMsg::Inner(msg))
}

fn quit() -> Message {
    Message::Window(WindowMsg::QuitRequested)
}

fn choose(choice: ProjectCloseChoice) -> Message {
    Message::Project(ProjectMsg::AppQuitConfirm(choice))
}

/// A booted app with its main window open, a saved sheet open in a tab with
/// one rectangle selected, and a Preferences Save of a keyboard change whose
/// write task is handed back unrun.
fn saving_with_a_sheet_open(dir: &Path) -> (TaskDriver, Signex, PathBuf, Task<Message>) {
    let (mut app, boot) = Signex::new();
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    assert!(app.ui_state.main_window_opened, "fixture: the main window");
    app.ui_state.first_run_tour_open = false;
    let path = open_sheet(&mut app, dir);
    driver
        .send(&mut app, Message::Preferences(PreferencesMsg::Open))
        .expect("Preferences opened");
    driver
        .send(&mut app, pref(PrefMsg::KeymapCreateCustomProfile))
        .expect("the page changed");
    let save = app.update(pref(PrefMsg::Save));
    assert!(
        app.ui_state.preferences_keymap_writing.is_some(),
        "fixture: the write runs"
    );
    (driver, app, path, save)
}

/// A saved sheet with one rectangle, open in the active tab and selected.
fn open_sheet(app: &mut Signex, dir: &Path) -> PathBuf {
    let rect = SchDrawing::Rect {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(10.0, 10.0),
        end: Point::new(30.0, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    let id = rect.uuid();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        drawings: vec![rect],
        ..Default::default()
    };
    let path = dir.join("quit-wait.snxsch");
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.mark_saved();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "quit-wait".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path.clone());
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(id, SelectedKind::Drawing)];
    app.update_selection_info();
    path
}

/// Type a new width for the selected rectangle and leave the box: one edit.
fn edit_the_sheet(app: &mut Signex, path: &Path, width: &str) {
    let field = DrawingFieldId::RectWidth;
    let panel = |msg| Message::Dock(DockMessage::Panel(msg));
    let _ = app.update(panel(PanelMsg::DrawingFieldTyping(field, width.into())));
    let _ = app.update(panel(PanelMsg::DrawingFieldLeft(field)));
    assert!(
        app.document_state.is_document_dirty(path),
        "fixture: the edit made the sheet unsaved"
    );
}

fn revision(app: &mut Signex, path: &Path) -> Option<u64> {
    app.document_state.track_document_revisions();
    app.document_state.document_revision(path)
}

/// The sheet edited and unsaved, the quit asked and Discard All chosen: the
/// returned task is the cleanup and the quit's keymap wait, unrun.
fn discard_all_with_the_write_running(
    driver: &mut TaskDriver,
    app: &mut Signex,
    path: &Path,
) -> Task<Message> {
    edit_the_sheet(app, path, "25");
    driver.send(app, quit()).expect("the quit asked");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the Exit confirm is up");
    assert!(confirm.dirty_paths.iter().any(|p| p == path));
    let discard = app.update(choose(ProjectCloseChoice::DiscardAll));
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "fixture: Discard All answered the confirm"
    );
    discard
}

fn assert_the_quit_asks_about(driver: &TaskDriver, app: &Signex, path: &Path) {
    assert!(!driver.has_exited(), "the quit exited and lost the edit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm opened again");
    assert!(
        confirm.dirty_paths.iter().any(|p| p == path),
        "the edited sheet is listed"
    );
    assert!(app.document_state.is_document_dirty(path), "the edit kept");
}

/// Quit with nothing unsaved, an edit while the write runs, then the write
/// saves: the Exit confirm opens and the app stays open.
#[test]
fn an_edit_during_the_wait_asks_before_exit() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path, save) = saving_with_a_sheet_open(dir.path());
    let quit = app.update(quit());
    assert!(app.ui_state.app_quit_confirm.is_none(), "fixture: no ask");

    edit_the_sheet(&mut app, &path, "45");
    let _written = driver.outputs(save).expect("the write ran");
    driver.settle(&mut app, quit).expect("the quit settled");

    assert_the_quit_asks_about(&driver, &app, &path);
}

/// Discard All, and nothing edited while the write runs: the quit exits
/// without asking a second time.
#[test]
fn discard_all_then_no_edit_during_the_wait_exits_without_asking_again() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path, save) = saving_with_a_sheet_open(dir.path());
    let discard = discard_all_with_the_write_running(&mut driver, &mut app, &path);

    let _written = driver.outputs(save).expect("the write ran");
    driver.settle(&mut app, discard).expect("the quit settled");

    assert!(driver.has_exited(), "Discard All exits");
    assert!(app.ui_state.app_quit_confirm.is_none(), "asked again");
}

/// Discard All, then the discarded sheet edited again while the write
/// runs: the quit asks again for that sheet.
#[test]
fn discard_all_then_an_edit_during_the_wait_asks_again() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path, save) = saving_with_a_sheet_open(dir.path());
    let discard = discard_all_with_the_write_running(&mut driver, &mut app, &path);
    let answered = revision(&mut app, &path);

    edit_the_sheet(&mut app, &path, "45");
    assert_ne!(
        revision(&mut app, &path),
        answered,
        "fixture: the edit moved the sheet's revision"
    );
    let _written = driver.outputs(save).expect("the write ran");
    driver.settle(&mut app, discard).expect("the quit settled");

    assert_the_quit_asks_about(&driver, &app, &path);
}

/// A value only typed in its Properties box while the write runs (never
/// left): the quit commits it, as a quit does, and asks before exit.
#[test]
fn a_value_still_typed_during_the_wait_asks_before_exit() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path, save) = saving_with_a_sheet_open(dir.path());
    let quit = app.update(quit());
    assert!(app.ui_state.app_quit_confirm.is_none(), "fixture: no ask");

    let field = DrawingFieldId::RectWidth;
    let typing = PanelMsg::DrawingFieldTyping(field, "45".into());
    let _ = app.update(Message::Dock(DockMessage::Panel(typing)));
    let _written = driver.outputs(save).expect("the write ran");
    driver.settle(&mut app, quit).expect("the quit settled");

    assert_the_quit_asks_about(&driver, &app, &path);
}

/// The write the first quit waits for.
#[derive(Debug, Clone, Copy)]
enum Waits {
    Keymap,
    RuleProfile,
}

/// A quit that waits with its Discard All answered for an unsaved sheet,
/// and a second quit whose prompt lists that sheet.
struct TwoQuits {
    driver: TaskDriver,
    app: Signex,
    sheet: PathBuf,
    /// The sheet's recovery copy.
    copy: PathBuf,
    /// The first quit's wait, unrun.
    first_wait: Task<Message>,
    _recovery: tempfile::TempDir,
}

fn two_quits(dir: &Path, waits: Waits) -> TwoQuits {
    let (mut driver, mut app, sheet, save) = saving_with_a_sheet_open(dir);
    let recovery = tempfile::tempdir().unwrap();
    (app.document_state.autosave).set_dir(Some(recovery.path().to_path_buf()));
    app.ui_state.autosave_enabled = true;
    let save = match waits {
        Waits::Keymap => Some(save),
        Waits::RuleProfile => {
            driver.settle(&mut app, save).expect("the save settled");
            // The quit's wait runs the queue itself.
            let _worker = app.persist_machine_rules();
            None
        }
    };
    let first_wait = discard_all_with_the_write_running(&mut driver, &mut app, &sheet);
    let tick = Message::Autosave(AutosaveMsg::Ticked);
    driver.send(&mut app, tick).expect("the tick settled");
    let copy = sidecar::sidecar_path(recovery.path(), &sheet);
    assert!(copy.exists(), "fixture: the tick wrote a copy");
    if let Some(save) = save {
        // Its result is not handled yet; the wait sees the write end.
        let _written = driver.outputs(save).expect("the write ran");
    }
    let _ = app.update(quit());
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the second quit asks");
    assert_eq!(confirm.dirty_paths, [sheet.as_path()]);
    TwoQuits {
        driver,
        app,
        sheet,
        copy,
        first_wait,
        _recovery: recovery,
    }
}

/// Cancel is the last answer: the end of the first quit's wait does not
/// close the window over it (#4567), with the sheet unsaved or saved since.
fn a_cancel_outlives_the_first_wait(waits: Waits, is_saved_since: bool) {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let mut t = two_quits(dir.path(), waits);

    let _ = t.app.update(choose(ProjectCloseChoice::Cancel));
    if is_saved_since {
        let engine = t.app.document_state.engines.get_mut(&t.sheet);
        engine.expect("fixture: the sheet is open").mark_saved();
        t.app.document_state.mark_document_clean(&t.sheet);
    }
    (t.driver.settle(&mut t.app, t.first_wait)).expect("the wait settled");

    assert!(!t.driver.has_exited(), "{waits:?}: Cancel was the answer");
    assert!(t.app.ui_state.main_window_opened);
    assert!(t.app.ui_state.app_quit_confirm.is_none(), "nothing asked");
    if !is_saved_since {
        assert!(t.app.document_state.is_document_dirty(&t.sheet));
        assert!(t.copy.exists(), "{waits:?}: the recovery copy is gone");
    }

    t.driver.send(&mut t.app, quit()).expect("the quit settled");
    if !is_saved_since {
        assert_the_quit_asks_about(&t.driver, &t.app, &t.sheet);
        (t.driver)
            .send(&mut t.app, choose(ProjectCloseChoice::DiscardAll))
            .expect("the quit settled");
    }
    assert!(t.driver.has_exited(), "{waits:?}: a new quit goes through");
}

#[test]
fn a_cancel_outlives_an_earlier_keymap_wait() {
    a_cancel_outlives_the_first_wait(Waits::Keymap, false);
}

#[test]
fn a_cancel_outlives_an_earlier_rule_profile_wait() {
    a_cancel_outlives_the_first_wait(Waits::RuleProfile, false);
}

#[test]
fn a_cancel_outlives_an_earlier_wait_once_the_work_is_saved() {
    a_cancel_outlives_the_first_wait(Waits::Keymap, true);
}

#[test]
fn a_cancel_outlives_an_earlier_profile_wait_once_the_work_is_saved() {
    a_cancel_outlives_the_first_wait(Waits::RuleProfile, true);
}

/// The first wait ends while the second quit's prompt is open: the prompt
/// waits for its answer, and that answer decides.
fn an_open_prompt_outlives_the_first_wait(waits: Waits) {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let mut t = two_quits(dir.path(), waits);

    (t.driver.settle(&mut t.app, t.first_wait)).expect("the wait settled");

    assert_the_quit_asks_about(&t.driver, &t.app, &t.sheet);
    assert!(t.copy.exists(), "{waits:?}: the recovery copy is gone");
    (t.driver)
        .send(&mut t.app, choose(ProjectCloseChoice::DiscardAll))
        .expect("the quit settled");
    assert!(t.driver.has_exited(), "{waits:?}: Discard All exits");
    assert!(!t.copy.exists());
}

#[test]
fn an_open_prompt_outlives_an_earlier_keymap_wait() {
    an_open_prompt_outlives_the_first_wait(Waits::Keymap);
}

#[test]
fn an_open_prompt_outlives_an_earlier_rule_profile_wait() {
    an_open_prompt_outlives_the_first_wait(Waits::RuleProfile);
}

/// Discard All in the second prompt while the first wait still runs: the
/// quit goes on with that wait and exits.
#[test]
fn a_second_discard_all_goes_on_with_the_wait_that_runs() {
    for waits in [Waits::Keymap, Waits::RuleProfile] {
        let _root = IsolatedConfigRoot::new();
        let dir = tempfile::tempdir().unwrap();
        let mut t = two_quits(dir.path(), waits);

        let second = t.app.update(choose(ProjectCloseChoice::DiscardAll));
        (t.driver)
            .settle(&mut t.app, Task::batch([t.first_wait, second]))
            .expect("the quit settled");

        assert!(t.driver.has_exited(), "{waits:?}: the quit exits");
        assert!(t.app.ui_state.app_quit_confirm.is_none());
    }
}

/// Nothing unsaved and nothing edited: the quit waits for the write and
/// exits, as before.
#[test]
fn no_edit_during_the_wait_exits() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, _path, save) = saving_with_a_sheet_open(dir.path());
    let quit = app.update(quit());

    let _written = driver.outputs(save).expect("the write ran");
    driver.settle(&mut app, quit).expect("the quit settled");

    assert!(driver.has_exited(), "the quit exits");
    assert!(app.ui_state.app_quit_confirm.is_none(), "nothing asked");
}
