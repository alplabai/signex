//! The main window's fullscreen flag arrives as the fork's `ModeChanged`
//! event (#2256): one message per change, no mode re-query after a resize.

use crate::app::{Message, Signex, WindowMsg};

const MONITOR: iced::Size = iced::Size::new(1440.0, 900.0);

fn app_with_main_window() -> (Signex, iced::window::Id) {
    let (mut app, _task) = Signex::new();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.ui_state.main_window_monitor_size = Some(MONITOR);
    app.ui_state.window_size = (MONITOR.width, MONITOR.height);
    (app, main)
}

fn fullscreen_changed(id: iced::window::Id, fullscreen: bool) -> Message {
    Message::Window(WindowMsg::WindowFullscreenChanged(id, fullscreen))
}

#[test]
fn a_main_window_event_sets_and_clears_the_fullscreen_state() {
    let (mut app, main) = app_with_main_window();

    let _ = app.update(fullscreen_changed(main, true));
    assert!(app.ui_state.main_window_fullscreen);
    assert!(app.ui_state.main_window_is_fullscreen());

    let _ = app.update(fullscreen_changed(main, false));
    assert!(!app.ui_state.main_window_fullscreen);
    assert!(!app.ui_state.main_window_is_fullscreen());
}

#[test]
fn another_windows_event_leaves_the_main_window_alone() {
    let (mut app, main) = app_with_main_window();
    let other = iced::window::Id::unique();

    let _ = app.update(fullscreen_changed(other, true));
    assert!(!app.ui_state.main_window_is_fullscreen());

    let _ = app.update(fullscreen_changed(main, true));
    let _ = app.update(fullscreen_changed(other, false));
    assert!(app.ui_state.main_window_is_fullscreen());
}

/// The flag alone is not enough: a window already narrower than its monitor
/// (shrinking out of fullscreen) is not fullscreen, and the exit event
/// spawns no follow-up query task.
#[test]
fn a_shrunk_window_is_not_fullscreen_and_the_exit_event_runs_no_task() {
    let (mut app, main) = app_with_main_window();
    let _ = app.update(fullscreen_changed(main, true));
    app.ui_state.window_size = (1000.0, 700.0);
    assert!(!app.ui_state.main_window_is_fullscreen());

    let task = app.update(fullscreen_changed(main, false));

    assert_eq!(task.units(), 0);
}

/// The flag wins over a monitor-sized window: one still monitor-wide when
/// the exit is reported is not fullscreen.
#[test]
fn a_monitor_wide_window_ends_not_fullscreen_when_the_exit_is_reported() {
    let (mut app, main) = app_with_main_window();
    let _ = app.update(fullscreen_changed(main, true));
    assert!(app.ui_state.main_window_is_fullscreen());

    let _ = app.update(fullscreen_changed(main, false));

    assert_eq!(
        app.ui_state.window_size,
        (MONITOR.width, MONITOR.height),
        "still monitor-wide"
    );
    assert!(!app.ui_state.main_window_is_fullscreen());
}

/// A main-window resize schedules the monitor read and nothing else (no mode
/// query). The first resize arms the geometry settle timer; the second adds
/// no task of its own, so its units are exactly the monitor read's. Only the
/// native macOS style reads the monitor, so only there is that read non-empty.
#[test]
fn a_main_window_resize_schedules_only_the_monitor_read() {
    let (mut app, main) = app_with_main_window();
    #[cfg(target_os = "macos")]
    {
        use crate::chrome::controls::WindowControlsPlacement::Auto;
        app.ui_state.window_controls_placement_at_boot = Auto;
        app.ui_state.window_controls_placement = Auto;
        assert!(app.main_window_monitor_task(main).units() > 0);
    }
    let resized = || Message::Window(WindowMsg::WindowResizedFor(main, 1000.0, 700.0));
    let _ = app.update(resized());

    let task = app.update(resized());

    assert_eq!(task.units(), app.main_window_monitor_task(main).units());
    assert!(
        !app.ui_state.main_window_fullscreen,
        "a resize sets no flag"
    );
}
