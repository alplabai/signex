//! The main window stays usable while a quit waits for the keyboard
//! shortcuts write: when the write saves, an edit made during the wait opens
//! the Exit confirm again instead of being lost on exit (#3991). What was
//! unsaved and unchanged since the wait started is not asked about again, so
//! Discard All does not loop.

use std::path::{Path, PathBuf};

use iced::Task;

use super::keymap_kept_draft_tests::make_the_write_fail;
use crate::app::{
    Message, PreferencesMsg, ProjectCloseChoice, ProjectMsg, Signex, TabInfo, TabKind, WindowMsg,
};
use crate::autosave::{AutosaveMsg, sidecar};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::dock::DockMessage;
use crate::panels::{DrawingFieldId, PanelMsg};
use crate::preferences::PrefMsg;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;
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
    /// The worker of the rule profile write, unrun. Until it reports, its
    /// write stays the running one of the queue.
    worker: Task<Message>,
    /// The result of the shortcuts write, not handled yet.
    written: Vec<Message>,
    _recovery: tempfile::TempDir,
}

impl TwoQuits {
    fn save_the_sheet(&mut self) {
        let engine = self.app.document_state.engines.get_mut(&self.sheet);
        engine.expect("fixture: the sheet is open").mark_saved();
        self.app.document_state.mark_document_clean(&self.sheet);
    }
}

/// Why the rule profile write fails in [`two_quits_over_a_failing_write`].
const DISK_FULL: &str = "the disk was full";

/// The rule profile write the queue runs now fails.
fn fail_the_profile_write(app: &Signex) {
    let write = app.running_profile_write().expect("fixture: a write runs");
    app.profile_write_gate.fail_write(write.seq, DISK_FULL);
}

fn two_quits(dir: &Path, waits: Waits) -> TwoQuits {
    two_quits_with(dir, waits, false)
}

fn two_quits_over_a_failing_write(dir: &Path, waits: Waits) -> TwoQuits {
    two_quits_with(dir, waits, true)
}

fn two_quits_with(dir: &Path, waits: Waits, fails: bool) -> TwoQuits {
    let (mut driver, mut app, sheet, save) = saving_with_a_sheet_open(dir);
    let recovery = tempfile::tempdir().unwrap();
    (app.document_state.autosave).set_dir(Some(recovery.path().to_path_buf()));
    app.ui_state.autosave_enabled = true;
    let mut worker = Task::none();
    let save = match waits {
        Waits::Keymap => Some(save),
        Waits::RuleProfile => {
            driver.settle(&mut app, save).expect("the save settled");
            // The quit's wait runs the queue itself.
            worker = app.persist_machine_rules();
            if fails {
                fail_the_profile_write(&app);
            }
            None
        }
    };
    let mut written = Vec::new();
    let first_wait = discard_all_with_the_write_running(&mut driver, &mut app, &sheet);
    let tick = Message::Autosave(AutosaveMsg::Ticked);
    driver.send(&mut app, tick).expect("the tick settled");
    let copy = sidecar::sidecar_path(recovery.path(), &sheet);
    assert!(copy.exists(), "fixture: the tick wrote a copy");
    if let Some(save) = save {
        if fails {
            make_the_write_fail();
        }
        // Its result is not handled yet; the wait sees the write end.
        written = driver.outputs(save).expect("the write ran");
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
        worker,
        written,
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
        t.save_the_sheet();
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

/// The shortcuts write fails after the Cancel: no prompt opens by itself,
/// Messages names it, and the next quit asks about it.
#[test]
fn a_shortcuts_write_failing_after_a_cancel_is_asked_about_by_the_next_quit() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let mut t = two_quits_over_a_failing_write(dir.path(), Waits::Keymap);
    let _ = t.app.update(choose(ProjectCloseChoice::Cancel));
    t.save_the_sheet();
    let lines = OwnLines::begin();

    (t.driver.settle(&mut t.app, t.first_wait)).expect("the wait settled");
    for message in t.written {
        (t.driver.send(&mut t.app, message)).expect("the result settled");
    }

    assert!(!t.driver.has_exited());
    assert!(t.app.ui_state.app_quit_confirm.is_none(), "nothing asked");
    assert!(lines.said("Exit: the keyboard shortcuts were not saved"));

    t.driver.send(&mut t.app, quit()).expect("the quit settled");
    assert!(!t.driver.has_exited(), "the draft is not lost");
    let confirm = t.app.ui_state.app_quit_confirm.as_ref();
    assert!(confirm.expect("the next quit asks").keymap_draft);
}

/// The same for a rule profile write, which the next quit runs again first;
/// it fails again.
#[test]
fn a_profile_write_failing_after_a_cancel_is_asked_about_by_the_next_quit() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let mut t = two_quits_over_a_failing_write(dir.path(), Waits::RuleProfile);
    let _ = t.app.update(choose(ProjectCloseChoice::Cancel));
    t.save_the_sheet();
    let lines = OwnLines::begin();

    (t.driver.settle(&mut t.app, t.first_wait)).expect("the wait settled");

    assert!(!t.driver.has_exited());
    assert!(t.app.ui_state.app_quit_confirm.is_none(), "nothing asked");
    assert!(lines.said(DISK_FULL), "Messages names it");
    (t.driver.settle(&mut t.app, t.worker)).expect("the worker reported");
    assert!(
        t.app.document_state.profile_writes_idle(),
        "fixture: the failed write ended, so the next one is the quit's own"
    );

    let next = t.app.update(quit());
    fail_the_profile_write(&t.app);
    t.driver.settle(&mut t.app, next).expect("the quit settled");
    assert!(!t.driver.has_exited(), "the change is not lost");
    assert!(t.app.ui_state.app_quit_confirm.is_some());
    let writes = t.app.ui_state.quit_profile_writes.as_deref();
    assert!(writes.is_some_and(|w| w.is_asking()), "it is listed");
}

/// An app with a shortcuts draft kept from a failed write, and an unsaved
/// sheet that can be saved. No prompt is up.
fn with_a_kept_draft_and_an_unsaved_sheet(dir: &Path) -> (TaskDriver, Signex, PathBuf) {
    let (mut driver, mut app, sheet, save) = saving_with_a_sheet_open(dir);
    std::fs::write(&sheet, "as it was").expect("the sheet's file");
    let engine = app.document_state.engines.get_mut(&sheet);
    let engine = engine.expect("fixture: the sheet is open");
    engine.set_path(Some(sheet.clone()));
    crate::test_adapter::saves_to_disk(&mut app);
    make_the_write_fail();
    let asked = app.update(quit());
    let written = driver.outputs(save).expect("the write ran");
    driver.settle(&mut app, asked).expect("the quit settled");
    for message in written {
        driver.send(&mut app, message).expect("the result settled");
    }
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the quit asks about the draft");
    assert!(confirm.keymap_draft);
    driver
        .send(&mut app, choose(ProjectCloseChoice::Cancel))
        .expect("Cancel settled");
    edit_the_sheet(&mut app, &sheet, "25");
    (driver, app, sheet)
}

/// Save All, then a second quit answered with Discard All and a third with
/// Cancel, all before the saves land. Their end asks to close by itself, not
/// as a new quit: it must still ask about the draft, which Cancel took back
/// from the Discard All (#4567).
#[test]
fn a_save_all_ending_after_a_cancel_asks_about_the_draft_again() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, sheet) = with_a_kept_draft_and_an_unsaved_sheet(dir.path());
    let _ = app.update(quit());
    assert!(app.ui_state.app_quit_confirm.is_some(), "fixture: it asks");
    let save_all = app.update(choose(ProjectCloseChoice::SaveAll));
    let _ = app.update(quit());
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the saves have not landed");
    assert!(confirm.keymap_draft, "fixture: the draft is listed");
    // A rule profile write for the quit to wait for.
    let _worker = app.persist_machine_rules();
    let wait = app.update(choose(ProjectCloseChoice::DiscardAll));
    assert!(app.ui_state.app_quit_confirm.is_none(), "fixture: it waits");
    let _ = app.update(quit());
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the third quit asks");
    assert!(!confirm.keymap_draft, "the draft was answered");
    let _ = app.update(choose(ProjectCloseChoice::Cancel));

    driver.settle(&mut app, save_all).expect("Save All settled");
    assert!(
        !app.document_state.is_document_dirty(&sheet),
        "fixture: the sheet was saved"
    );
    driver.settle(&mut app, wait).expect("the wait settled");

    assert!(!driver.has_exited(), "the quit exited and lost the draft");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm is up");
    assert!(confirm.keymap_draft, "the draft is listed again");
    assert!(app.has_kept_keymap_draft());
}

/// Discard All in the second prompt while the first wait still runs: the
/// quit goes on with that wait and exits. Guards against a quit that gets
/// stuck behind the wait it joined.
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
