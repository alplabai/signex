//! A quit while a picked file is still being made: the file is whole when
//! the app has exited, and an export that failed or was dropped holds
//! nothing. The package of an Export Job: `output_job/quit_tests.rs`.

use std::path::Path;

use iced::Task;

use crate::app::{Message, Signex, WindowMsg};
use crate::io_ports::SavePick;
use crate::task_driver::TaskDriver;

const WHOLE: &[u8] = b"the whole file";

fn window_app() -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.main_window_opened = true;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app
}

/// An export into `path`, admitted now; its layout gives `made`.
fn export(app: &Signex, path: &Path, made: Result<Vec<u8>, String>) -> Task<Message> {
    let file = app.admit_picked_file(&SavePick::for_test(path));
    Task::perform(file.write_made(move || made), |_| Message::noop())
}

/// `quit` looks at the exports twice and goes on waiting.
fn assert_it_waits(
    driver: &mut TaskDriver,
    app: &mut Signex,
    mut quit: Task<Message>,
) -> Task<Message> {
    for _ in 0..2 {
        let looks = driver.outputs(quit).expect("the wait looks again");
        assert!(!driver.has_exited(), "the quit did not wait");
        quit = Task::batch(looks.into_iter().map(|message| app.update(message)));
        assert!(app.ui_state.running_exports.is_quit_waiting());
    }
    quit
}

#[test]
fn a_quit_while_a_file_is_made_leaves_the_whole_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let path = dir.path().join("report.txt");
    let mut app = window_app();
    let export = export(&app, &path, Ok(WHOLE.to_vec()));
    let mut driver = TaskDriver::new();

    let quit = app.update(Message::Window(WindowMsg::QuitRequested));
    let quit = assert_it_waits(&mut driver, &mut app, quit);
    assert!(is_card_up(&app), "the person sees why");
    app.document_view.close_error_notice();
    let again = app.update(Message::Window(WindowMsg::QuitRequested));
    driver.settle(&mut app, again).expect("it settled");
    assert!(!driver.has_exited(), "asking twice does not cut it short");
    assert!(is_card_up(&app), "asking again says it again");
    driver
        .settle(&mut app, Task::batch([export, quit]))
        .expect("the quit settled");

    assert!(driver.has_exited(), "the quit exits");
    assert_eq!(std::fs::read(&path).expect("the file"), WHOLE);
}

fn is_card_up(app: &Signex) -> bool {
    app.document_view.error_notice == Some(super::export_wait_card())
}

/// The edit opens the Exit confirm, and the wait's card is gone.
#[test]
fn an_edit_while_a_quit_waits_for_an_export_asks_before_exit() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let path = dir.path().join("report.txt");
    let edited = dir.path().join("a.snxsch");
    let mut app = window_app();
    let export = export(&app, &path, Ok(WHOLE.to_vec()));
    let mut driver = TaskDriver::new();

    let quit = app.update(Message::Window(WindowMsg::QuitRequested));
    let quit = assert_it_waits(&mut driver, &mut app, quit);
    app.document_state.mark_document_dirty(&edited);
    driver
        .settle(&mut app, Task::batch([export, quit]))
        .expect("the quit settled");

    assert!(!driver.has_exited(), "the quit exited and lost the edit");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm opened");
    assert_eq!(confirm.dirty_paths, [edited]);
    assert!(!is_card_up(&app), "the wait is over");
    assert_eq!(std::fs::read(&path).expect("the file"), WHOLE);
}

/// An export started once the quit no longer waits for one, in its last wait
/// before the window closes (#4567), is finished before the app exits.
#[test]
fn an_export_started_in_the_last_wait_is_finished_too() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let path = dir.path().join("report.txt");
    let mut app = window_app();
    let mut driver = TaskDriver::new();

    let last_wait = app.update(Message::Window(WindowMsg::QuitRequested));
    assert!(
        !app.ui_state.running_exports.is_quit_waiting(),
        "fixture: no export runs"
    );
    let export = export(&app, &path, Ok(WHOLE.to_vec()));
    driver
        .settle(&mut app, Task::batch([last_wait, export]))
        .expect("the quit settled");

    assert!(driver.has_exited(), "the quit exits");
    assert!(app.ui_state.app_quit_confirm.is_none(), "nothing asked");
    assert_eq!(std::fs::read(&path).expect("the file"), WHOLE);
}

#[test]
fn a_headless_end_and_a_closed_window_wait_for_the_file_too() {
    for is_headless in [true, false] {
        let dir = tempfile::tempdir().expect("a temp folder");
        let path = dir.path().join("report.txt");
        let mut app = window_app();
        let export = export(&app, &path, Ok(WHOLE.to_vec()));
        let mut driver = TaskDriver::new();

        let quit = if is_headless {
            app.end_headless_session()
        } else {
            let main = app.ui_state.main_window_id.expect("the window");
            app.update(Message::Window(WindowMsg::SecondaryWindowClosed(main)))
        };
        let quit = assert_it_waits(&mut driver, &mut app, quit);
        driver
            .settle(&mut app, Task::batch([export, quit]))
            .expect("the quit settled");

        assert!(driver.has_exited(), "headless: {is_headless}");
        assert_eq!(std::fs::read(&path).expect("the file"), WHOLE);
    }
}

#[test]
fn an_export_that_failed_or_was_dropped_does_not_hold_the_quit() {
    for is_dropped in [true, false] {
        let dir = tempfile::tempdir().expect("a temp folder");
        let path = dir.path().join("report.txt");
        let mut app = window_app();
        let mut export = export(&app, &path, Err("no layout".into()));
        let mut driver = TaskDriver::new();

        let quit = app.update(Message::Window(WindowMsg::QuitRequested));
        let quit = assert_it_waits(&mut driver, &mut app, quit);
        if is_dropped {
            export = Task::none();
        }
        driver
            .settle(&mut app, Task::batch([export, quit]))
            .expect("the quit settled");

        assert!(driver.has_exited(), "dropped: {is_dropped}");
        assert!(!path.exists(), "nothing was written");
    }
}
