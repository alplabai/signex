//! A keyboard shortcuts write still running at quit that fails, or is still
//! running at the quit's limit, keeps the page's edits and opens the Exit
//! confirm instead of quitting (#3325, Caner 2026-12-16). Discard All there
//! does not wait for the write again. Once the main window has closed the
//! quit still exits. The kept flag may stand while Preferences is open; a
//! save that lands, Discard & Close and Reload from disk clear it.

use iced::Task;

use super::keymap_kept_draft_tests::{destroy_preferences_window, make_the_write_fail};
use crate::app::agent::journal::append::Journal;
use crate::app::agent::journal::tests_support::hold_line;
use crate::app::{Message, PreferencesMsg, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::preferences::{KeymapReloadMsg, PrefMsg};
use crate::task_driver::TaskDriver;

fn pref(msg: PrefMsg) -> Message {
    Message::Preferences(PreferencesMsg::Inner(msg))
}

fn quit() -> Message {
    Message::Window(WindowMsg::QuitRequested)
}

fn choose(choice: ProjectCloseChoice) -> Message {
    Message::Project(ProjectMsg::AppQuitConfirm(choice))
}

/// A booted app with its main window open, Preferences open, a new custom
/// profile on the Keyboard shortcuts page and Save pressed. The task Save
/// returned, which runs the write, is handed back unrun.
fn saving_a_keyboard_change() -> (TaskDriver, Signex, Task<Message>) {
    let (mut app, boot) = Signex::new();
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    assert!(app.ui_state.main_window_opened, "fixture: the main window");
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
    (driver, app, save)
}

/// Feed `messages` through `update`, settling what each returns.
fn feed(driver: &mut TaskDriver, app: &mut Signex, messages: Vec<Message>) {
    for message in messages {
        driver.send(app, message).expect("the message settled");
    }
}

/// The quit did not exit: the Exit confirm lists Keyboard shortcuts and the
/// page keeps the edits, with Preferences still open.
fn assert_the_quit_asks(driver: &TaskDriver, app: &Signex) {
    assert_the_quit_asks_with(driver, app, true);
}

/// [`assert_the_quit_asks`], with Preferences open or closed as it was.
fn assert_the_quit_asks_with(driver: &TaskDriver, app: &Signex, preferences_open: bool) {
    assert!(!driver.has_exited(), "the quit went on to exit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm is up");
    assert!(confirm.keymap_draft, "Keyboard shortcuts are listed");
    assert!(app.has_kept_keymap_draft(), "the draft is kept");
    assert_eq!(app.ui_state.preferences_open, preferences_open);
    let ui = &app.ui_state;
    assert!(
        ui.preferences_keymap_editor
            .differs_from(&ui.keymap_profiles),
        "the page keeps the edits"
    );
}

/// The write fails, and its result arrives before quit's wait ends.
#[test]
fn a_write_failing_at_quit_asks_when_its_result_comes_first() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    make_the_write_fail();
    let quit = app.update(quit());
    let written = driver.outputs(save).expect("the write ran");

    feed(&mut driver, &mut app, written);
    driver.settle(&mut app, quit).expect("the quit settled");

    assert_the_quit_asks(&driver, &app);
}

/// The write fails, and quit's wait ends before its result arrives.
#[test]
fn a_write_failing_at_quit_asks_when_its_result_comes_last() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    make_the_write_fail();
    let quit = app.update(quit());
    let written = driver.outputs(save).expect("the write ran");

    driver.settle(&mut app, quit).expect("the quit settled");
    assert_the_quit_asks(&driver, &app);
    feed(&mut driver, &mut app, written);

    assert_the_quit_asks(&driver, &app);
    assert!(app.ui_state.preferences_keymap_writing.is_none());
}

/// A write that never ends (its worker never started): the wait gives up at
/// the limit. Returns the app at the confirm.
fn quit_past_a_stuck_write() -> (TaskDriver, Signex) {
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    drop(save);
    driver.send(&mut app, quit()).expect("the quit settled");
    (driver, app)
}

#[test]
fn a_write_still_running_at_the_quit_limit_asks() {
    let _root = IsolatedConfigRoot::new();
    let (driver, app) = quit_past_a_stuck_write();

    assert_the_quit_asks(&driver, &app);
    let writing = app.ui_state.preferences_keymap_writing.as_ref();
    assert!(writing.is_some_and(|w| w.quit_gave_up), "the quit gave up");
}

/// Discard All in the confirm the stuck write opened exits without waiting
/// for that write again.
#[test]
fn discard_all_over_a_stuck_write_exits_without_waiting_for_it() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app) = quit_past_a_stuck_write();
    assert_the_quit_asks(&driver, &app);
    // Both quit waits (before the teardown and in the flush) take the write
    // from here: none is left for them.
    assert!(
        app.keymap_write_quit_waits_for().is_none(),
        "a later quit would wait for the stuck write again"
    );

    driver
        .send(&mut app, choose(ProjectCloseChoice::DiscardAll))
        .expect("Discard All settled");

    assert!(driver.has_exited(), "Discard All exits");
    assert!(!app.has_kept_keymap_draft(), "the draft is dropped");
    let writing = app.ui_state.preferences_keymap_writing.as_ref();
    assert!(
        writing.is_some_and(|w| !w.ended.is_set()),
        "fixture: the write was still stuck when Discard All exited"
    );
}

/// The main window closed (the quit's second round): a write that fails
/// then still lets the process exit; no confirm is opened with no window.
#[test]
fn a_write_failing_after_the_main_window_closed_still_exits() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    make_the_write_fail();
    let main = app.ui_state.main_window_id.expect("the main window");
    let closed = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(main)));
    assert!(!app.ui_state.main_window_opened, "no window left to ask in");

    driver
        .settle(&mut app, Task::batch([save, closed]))
        .expect("the quit settled");

    assert!(driver.has_exited(), "the process exits");
    assert!(app.ui_state.app_quit_confirm.is_none(), "nothing asked");
}

/// A first-round answer that arrives after the main window closed asks
/// nothing: the second round exits on its own.
#[test]
fn a_late_ask_after_the_main_window_closed_opens_no_confirm() {
    let _root = IsolatedConfigRoot::new();
    let (_driver, mut app, _save) = saving_a_keyboard_change();
    app.ui_state.main_window_opened = false;

    let _ = app.update(Message::Preferences(
        PreferencesMsg::KeymapWriteNotSavedAtQuit,
    ));

    assert!(app.ui_state.app_quit_confirm.is_none());
    assert!(!app.has_kept_keymap_draft());
}

/// A draft a failed write at quit kept, Preferences still open, the Exit
/// confirm cancelled and the write's cause removed.
fn kept_with_preferences_open() -> (TaskDriver, Signex) {
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    make_the_write_fail();
    let quit = app.update(quit());
    let written = driver.outputs(save).expect("the write ran");
    driver.settle(&mut app, quit).expect("the quit settled");
    feed(&mut driver, &mut app, written);
    assert_the_quit_asks(&driver, &app);
    driver
        .send(&mut app, choose(ProjectCloseChoice::Cancel))
        .expect("Cancel settled");
    assert!(app.ui_state.app_quit_confirm.is_none());
    assert!(app.has_kept_keymap_draft(), "fixture: kept while open");
    std::fs::remove_dir(crate::keymap::config_path().unwrap()).unwrap();
    (driver, app)
}

#[test]
fn a_save_that_lands_clears_the_kept_draft() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app) = kept_with_preferences_open();

    driver
        .send(&mut app, pref(PrefMsg::Save))
        .expect("the save settled");

    assert!(app.ui_state.preferences_keymap_writing.is_none());
    let ui = &app.ui_state;
    assert!(
        !ui.preferences_keymap_editor
            .differs_from(&ui.keymap_profiles),
        "the save landed"
    );
    assert!(ui.preferences_pages.keymap_not_saved.is_none());
    assert!(!app.has_kept_keymap_draft(), "nothing is kept");
}

#[test]
fn discard_and_close_clears_the_kept_draft() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app) = kept_with_preferences_open();

    driver
        .send(&mut app, pref(PrefMsg::DiscardAndClose))
        .expect("Discard & Close settled");

    assert!(!app.ui_state.preferences_open);
    assert!(!app.has_kept_keymap_draft(), "nothing is kept");
    let ui = &app.ui_state;
    assert!(
        !ui.preferences_keymap_editor
            .differs_from(&ui.keymap_profiles)
    );
}

#[test]
fn reload_from_disk_clears_the_kept_draft() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app) = kept_with_preferences_open();

    driver
        .send(
            &mut app,
            pref(PrefMsg::KeymapReload(KeymapReloadMsg::Requested)),
        )
        .expect("Reload asked");
    driver
        .send(
            &mut app,
            pref(PrefMsg::KeymapReload(KeymapReloadMsg::Confirmed)),
        )
        .expect("Reload settled");

    assert!(app.ui_state.preferences_open, "Preferences stays open");
    assert!(!app.has_kept_keymap_draft(), "nothing is kept");
    let ui = &app.ui_state;
    assert!(
        !ui.preferences_keymap_editor
            .differs_from(&ui.keymap_profiles)
    );
}

/// The quit waits for the write before any of its teardown: a quit that
/// asks has released nothing. A journal line queued when the write fails
/// is still queued after Cancel, not drained into a dropped flush (#2253).
#[test]
fn a_quit_that_asks_has_torn_nothing_down() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    let project = tempfile::tempdir().unwrap();
    hold_line(&mut app, project.path(), Journal::Edits, "{}".to_string());
    let lists_projects = app.agent.lists_projects;
    make_the_write_fail();
    let quit = app.update(quit());
    let written = driver.outputs(save).expect("the write ran");
    feed(&mut driver, &mut app, written);
    driver.settle(&mut app, quit).expect("the quit settled");
    assert_the_quit_asks(&driver, &app);

    driver
        .send(&mut app, choose(ProjectCloseChoice::Cancel))
        .expect("Cancel settled");

    assert_eq!(app.agent.journal.outstanding(), 1, "the line is queued");
    assert_eq!(app.agent.lists_projects, lists_projects);
    assert!(!driver.has_exited());
}

/// Discard All agrees to drop the draft; it goes when the quit does. An edit
/// in the last wait is asked about without the draft, and Cancel there
/// leaves the page's edits as they were (#4567).
#[test]
fn a_quit_called_off_after_discard_all_keeps_the_draft() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app) = kept_with_preferences_open();
    let page = app.ui_state.preferences_keymap_editor.clone();
    driver.send(&mut app, quit()).expect("the quit asked");
    assert_the_quit_asks(&driver, &app);
    let edited = std::path::PathBuf::from("/p/edited-in-the-wait.snxsch");

    let last_wait = app.update(choose(ProjectCloseChoice::DiscardAll));
    app.document_state.mark_document_dirty(&edited);
    driver
        .settle(&mut app, last_wait)
        .expect("the quit settled");

    assert!(!driver.has_exited(), "the quit exited and lost the edit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm is up");
    assert_eq!(confirm.dirty_paths, [edited]);
    assert!(!confirm.keymap_draft, "the draft was answered");
    driver
        .send(&mut app, choose(ProjectCloseChoice::Cancel))
        .expect("Cancel settled");
    assert!(app.has_kept_keymap_draft(), "the draft is kept");
    assert_eq!(app.ui_state.preferences_keymap_editor, page);

    driver.send(&mut app, quit()).expect("the quit asked");
    assert_the_quit_asks(&driver, &app);
    driver
        .send(&mut app, choose(ProjectCloseChoice::DiscardAll))
        .expect("the quit settled");
    assert!(driver.has_exited(), "Discard All exits");
    assert!(!app.has_kept_keymap_draft(), "the draft is dropped");
}

/// Cancel takes an earlier Discard All back, also when that quit's wait for
/// a rule profile write still runs: the next quit lists the draft (#4567).
#[test]
fn a_cancel_during_an_earlier_wait_takes_the_discard_back() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app) = kept_with_preferences_open();
    driver.send(&mut app, quit()).expect("the quit asked");
    let _worker = app.persist_machine_rules();
    let _wait = app.update(choose(ProjectCloseChoice::DiscardAll));
    assert!(app.ui_state.app_quit_confirm.is_none(), "fixture: it waits");
    let edited = std::path::PathBuf::from("/p/edited-in-the-wait.snxsch");
    app.document_state.mark_document_dirty(&edited);
    let _ = app.update(quit());
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: a second quit asks");
    assert!(!confirm.keymap_draft, "the draft was answered");

    let _ = app.update(choose(ProjectCloseChoice::Cancel));
    let _ = app.update(quit());

    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm is up");
    assert!(confirm.keymap_draft, "the draft is listed again");
    assert!(app.has_kept_keymap_draft());
}

/// A write that saves at quit: the quit goes on and exits, asking nothing.
#[test]
fn a_write_saving_at_quit_goes_on_to_exit() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    let quit = app.update(quit());
    let _written = driver.outputs(save).expect("the write ran");

    driver.settle(&mut app, quit).expect("the quit settled");

    assert!(driver.has_exited(), "the quit exits");
    assert!(app.ui_state.app_quit_confirm.is_none(), "nothing asked");
    assert!(!app.has_kept_keymap_draft());
}

/// Saving, then Preferences closed while the write runs (#3340's case).
fn saving_with_preferences_closed() -> (TaskDriver, Signex, Task<Message>) {
    let (driver, mut app, save) = saving_a_keyboard_change();
    destroy_preferences_window(&mut app);
    (driver, app, save)
}

/// Preferences closed mid-write, the write fails at quit and its result
/// comes first: the draft is kept by the closed window's path and the quit
/// asks.
#[test]
fn preferences_closed_a_write_failing_at_quit_asks_when_its_result_comes_first() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_with_preferences_closed();
    make_the_write_fail();
    let quit = app.update(quit());
    let written = driver.outputs(save).expect("the write ran");

    feed(&mut driver, &mut app, written);
    driver.settle(&mut app, quit).expect("the quit settled");

    assert_the_quit_asks_with(&driver, &app, false);
}

/// Preferences closed mid-write, the write fails at quit and the wait ends
/// before its result: the quit's answer keeps the draft and asks.
#[test]
fn preferences_closed_a_write_failing_at_quit_asks_when_its_result_comes_last() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_with_preferences_closed();
    make_the_write_fail();
    let quit = app.update(quit());
    let written = driver.outputs(save).expect("the write ran");

    driver.settle(&mut app, quit).expect("the quit settled");
    assert_the_quit_asks_with(&driver, &app, false);
    feed(&mut driver, &mut app, written);

    assert_the_quit_asks_with(&driver, &app, false);
    assert!(app.ui_state.preferences_keymap_writing.is_none());
}

/// Discard & Close while the write runs, then a quit whose wait sees it
/// fail: the edits were discarded, so nothing is kept and the quit exits.
#[test]
fn discard_and_close_mid_write_then_a_failing_write_at_quit_exits() {
    let _root = IsolatedConfigRoot::new();
    let (mut driver, mut app, save) = saving_a_keyboard_change();
    driver
        .send(&mut app, pref(PrefMsg::DiscardAndClose))
        .expect("Discard & Close settled");
    let writing = app.ui_state.preferences_keymap_writing.as_ref();
    assert!(
        writing.is_some_and(|w| w.discard_after),
        "fixture: discarded"
    );
    make_the_write_fail();
    let quit = app.update(quit());
    let _written = driver.outputs(save).expect("the write ran");

    driver.settle(&mut app, quit).expect("the quit settled");

    assert!(driver.has_exited(), "the quit exits");
    assert!(app.ui_state.app_quit_confirm.is_none(), "nothing asked");
    assert!(!app.has_kept_keymap_draft(), "nothing is kept");
}
