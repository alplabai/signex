//! Quit waits for the keyboard shortcuts write a Preferences Save started
//! (#3340): the file holds the page, or Messages says it was not saved.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use iced::Task;

use super::keymap_quit_wait::{KEYMAP_WRITE_QUIT_LIMIT, not_saved_line, wait_for_keymap_write};
use crate::app::{Message, PreferencesMsg, Signex};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::keymap::LockWait;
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

/// How long the test holds the shortcuts file's lock while the quit has not
/// gone past the keymap wait: under the write's own lock wait, so the write
/// still lands once it is released.
const LOCK_HOLD: Duration = Duration::from_secs(3);

/// #3340, through the real quit path: Save's keymap write is held on the
/// file's lock, and `flush_quit_writes_then` must not go on to the step after
/// its keymap wait (the preference-write wait, seen by its probe) until the
/// write ended. By the quit's last step the file holds the page, or Messages
/// says it was not saved.
#[test]
fn flush_quit_writes_then_waits_for_the_keymap_write_save_started() {
    let _root = IsolatedConfigRoot::new();
    let (mut app, save) = app_that_saved_a_keyboard_change();
    let path = crate::keymap::config_path().unwrap();
    let line = not_saved_line(KEYMAP_WRITE_QUIT_LIMIT);
    let before = crate::diagnostics::logged_count(&line);
    let past_keymap_wait = Arc::new(AtomicBool::new(false));
    let (locked_tx, locked_rx) = mpsc::channel();
    let holder = {
        let (path, past) = (path.clone(), past_keymap_wait.clone());
        std::thread::spawn(move || {
            crate::keymap::with_profile_file_locked(&path, LockWait::Blocking, || {
                locked_tx.send(()).unwrap();
                let started = Instant::now();
                while !past.load(Ordering::SeqCst) && started.elapsed() < LOCK_HOLD {
                    std::thread::sleep(Duration::from_millis(5));
                }
                past.load(Ordering::SeqCst)
            })
            .expect("the test holds the shortcuts file's lock")
        })
    };
    locked_rx
        .recv()
        .expect("the lock is held before the write starts");
    crate::fonts::install_wait_probe(past_keymap_wait);
    let at_quit_end = Arc::new(Mutex::new(None));
    let quit_end = {
        let (path, at_quit_end) = (path.clone(), at_quit_end.clone());
        Task::perform(
            async move { *at_quit_end.lock().unwrap() = Some(file_holds_the_page(&path)) },
            |()| Message::noop(),
        )
    };
    let quit = app.flush_quit_writes_then(quit_end);

    let _ = outputs(Task::batch([save, quit]));

    let went_past_held_write = holder.join().unwrap();
    assert!(
        !went_past_held_write,
        "the quit went past its keymap wait while the write was held"
    );
    let held = at_quit_end
        .lock()
        .unwrap()
        .expect("the quit reached its last step");
    let reported = crate::diagnostics::logged_count(&line) > before;
    assert!(held || reported, "the quit ended before the keymap write");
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
