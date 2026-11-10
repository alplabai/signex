//! The main window's mode flags, as reported by the iced fork's
//! `window::Event::ModeChanged` (one event per change, no re-query).

/// Maximized / minimized / fullscreen of one window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowModeFlags {
    pub maximized: bool,
    /// `None` where the platform cannot tell (Wayland, web).
    pub minimized: Option<bool>,
    pub fullscreen: bool,
}

#[cfg(test)]
mod tests {
    use crate::app::{Message, Signex, WindowMsg};

    use super::WindowModeFlags;

    fn flags(maximized: bool, minimized: Option<bool>, fullscreen: bool) -> WindowModeFlags {
        WindowModeFlags {
            maximized,
            minimized,
            fullscreen,
        }
    }

    fn app_with_main_window() -> (Signex, iced::window::Id) {
        let (mut app, _task) = Signex::new();
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        (app, main)
    }

    fn mode_changed(id: iced::window::Id, flags: WindowModeFlags) -> Message {
        Message::Window(WindowMsg::WindowModeChanged(id, flags))
    }

    #[test]
    fn a_main_window_mode_change_updates_every_flag() {
        let (mut app, main) = app_with_main_window();

        let _ = app.update(mode_changed(main, flags(true, Some(false), false)));
        assert_eq!(
            app.ui_state.main_window_mode,
            flags(true, Some(false), false)
        );
        assert!(!app.ui_state.main_window_is_fullscreen());

        let _ = app.update(mode_changed(main, flags(false, None, true)));
        assert_eq!(app.ui_state.main_window_mode, flags(false, None, true));
        assert!(app.ui_state.main_window_is_fullscreen());
    }

    #[test]
    fn another_windows_mode_change_leaves_the_main_window_alone() {
        let (mut app, main) = app_with_main_window();
        let _ = app.update(mode_changed(main, flags(true, Some(false), false)));

        let other = iced::window::Id::unique();
        let _ = app.update(mode_changed(other, flags(false, Some(true), true)));

        assert_eq!(
            app.ui_state.main_window_mode,
            flags(true, Some(false), false)
        );
        assert!(!app.ui_state.main_window_is_fullscreen());
    }

    /// Leaving fullscreen reads as not fullscreen at once, with no
    /// follow-up query task and no window-size heuristic.
    #[test]
    fn leaving_fullscreen_is_not_fullscreen_without_a_requery() {
        let (mut app, main) = app_with_main_window();
        app.ui_state.window_size = (1440.0, 900.0);
        let _ = app.update(mode_changed(main, flags(false, Some(false), true)));
        assert!(app.ui_state.main_window_is_fullscreen());

        let task = app.update(mode_changed(main, flags(false, Some(false), false)));

        assert_eq!(task.units(), 0);
        assert!(!app.ui_state.main_window_is_fullscreen());
    }

    /// A resize no longer queries the window mode.
    #[test]
    fn a_main_window_resize_schedules_no_mode_query() {
        let (mut app, main) = app_with_main_window();
        app.ui_state.main_window_mode = flags(false, Some(false), true);

        let _ = app.update(Message::Window(WindowMsg::WindowResizedFor(
            main, 1000.0, 700.0,
        )));

        assert!(
            app.ui_state.main_window_mode.fullscreen,
            "only the event changes it"
        );
    }
}
