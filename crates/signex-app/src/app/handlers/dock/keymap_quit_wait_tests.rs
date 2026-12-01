//! Quit waits for the keyboard shortcuts write a Preferences Save started
//! (#3340): the file holds the page, or Messages says it was not saved.

use std::time::Duration;

use iced::Task;

use super::keymap_quit_wait::{KEYMAP_WRITE_QUIT_LIMIT, not_saved_line, wait_for_keymap_write};
use crate::app::{Message, PreferencesMsg, Signex};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::persist::run_task::outputs;
use crate::preferences::PrefMsg;

fn send(app: &mut Signex, msg: PrefMsg) -> Task<Message> {
    app.update(Message::Preferences(PreferencesMsg::Inner(msg)))
}

/// A booted app whose Preferences Save started the keymap write; the task
/// Save returned is handed back, not run.
fn app_that_saved_a_keyboard_change() -> (Signex, Task<Message>) {
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = send(&mut app, PrefMsg::KeymapCreateCustomProfile);
    let save = send(&mut app, PrefMsg::Save);
    assert!(app.ui_state.preferences_keymap_writing.is_some());
    (app, save)
}

fn file_holds_the_page(path: &std::path::Path) -> bool {
    crate::keymap::load_profile_set_at(path)
        .map(|set| set.profiles().any(|profile| profile.id == "custom-1"))
        .unwrap_or(false)
}

/// A write still waiting on the profile lock is never cut short by quit:
/// quit waits past the lock's own deadline.
#[test]
fn quit_waits_longer_than_the_write_waits_for_its_lock() {
    let (quit, lock) = (KEYMAP_WRITE_QUIT_LIMIT, crate::keymap::LOCK_DEADLINE);
    assert!(quit > lock, "quit waits {quit:?}, the lock {lock:?}");
}

/// Quit asked while the write has not run: the wait ends at the deadline
/// and Messages says the shortcuts were not saved.
#[test]
fn quit_says_the_shortcuts_were_not_saved_when_the_write_never_ends() {
    let _root = IsolatedConfigRoot::new();
    let (app, _unrun_save) = app_that_saved_a_keyboard_change();
    let path = crate::keymap::config_path().unwrap();
    let limit = Duration::from_millis(50);
    let line = not_saved_line(limit);
    let before = crate::diagnostics::logged_count(&line);
    let ended = app
        .ui_state
        .preferences_keymap_writing
        .as_ref()
        .map(|writing| writing.ended.clone());

    let _ = outputs(wait_for_keymap_write(ended, limit, Task::none()));

    assert!(crate::diagnostics::logged_count(&line) > before, "{line}");
    assert!(!file_holds_the_page(&path));
}

/// Quit asked while the write is about to run: the quit holds until the
/// write ended, so the file holds the page and nothing is reported.
#[test]
fn quit_waits_for_the_keymap_write_and_the_file_holds_the_page() {
    let _root = IsolatedConfigRoot::new();
    let (app, save) = app_that_saved_a_keyboard_change();
    let path = crate::keymap::config_path().unwrap();
    let line = not_saved_line(Duration::from_secs(60));
    let before = crate::diagnostics::logged_count(&line);
    let ended = app
        .ui_state
        .preferences_keymap_writing
        .as_ref()
        .map(|writing| writing.ended.clone());
    let runner = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        let _ = outputs(save);
    });

    let _ = outputs(wait_for_keymap_write(
        ended,
        Duration::from_secs(60),
        Task::none(),
    ));

    assert!(
        file_holds_the_page(&path),
        "written before the quit went on"
    );
    assert_eq!(crate::diagnostics::logged_count(&line), before);
    runner.join().unwrap();
}

/// No write in flight: the quit goes straight on.
#[test]
fn quit_does_not_wait_without_a_keymap_write() {
    let started = std::time::Instant::now();
    let _ = outputs(wait_for_keymap_write(
        None,
        Duration::from_secs(60),
        Task::none(),
    ));
    assert!(started.elapsed() < Duration::from_secs(5));
}
