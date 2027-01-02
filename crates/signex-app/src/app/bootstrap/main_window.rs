//! The main window at boot: its settings and the call that opens it.

use crate::app::window_geometry::{SavedGeometry, apply_to_settings};
use crate::chrome::controls::{ChromePlatform, WindowControlsPlacement, resolve};

/// Multi-window (Phase 1): open the main OS window here. Phase 2
/// will open additional windows on demand when the user drags a
/// modal off the main window, and Phase 3 will do the same for
/// undocked tabs. The returned Task produces the settled Id once
/// winit confirms the window is mapped.
pub(super) fn open_main_window(
    controls: WindowControlsPlacement,
    restored: Option<&SavedGeometry>,
) -> (iced::window::Id, iced::Task<iced::window::Id>) {
    let native = resolve(ChromePlatform::current(), controls, None).is_native();
    let mut settings = main_window_settings(native);
    if let Some(saved) = restored {
        apply_to_settings(&mut settings, saved);
    }
    iced::window::open(settings)
}

/// Settings for the main window. Every case is borderless (the custom strip
/// replaces the title bar) except macOS with native traffic lights, where the
/// OS keeps its title bar, made transparent so the strip draws behind it.
pub(super) fn main_window_settings(native_decorations: bool) -> iced::window::Settings {
    iced::window::Settings {
        size: iced::Size::new(1400.0, 900.0),
        icon: super::bundled_window_icon(),
        // Without native decorations the strip draws the buttons, and the
        // 6 px strips in `resize_edges_overlay` provide edge resizing.
        decorations: native_decorations,
        // Without this winit closes the window on its own and the close
        // request never reaches the unsaved-changes guard.
        exit_on_close_request: false,
        platform_specific: native_title_bar(native_decorations),
        ..Default::default()
    }
}

#[cfg(target_os = "macos")]
fn native_title_bar(native: bool) -> iced::window::settings::PlatformSpecific {
    iced::window::settings::PlatformSpecific {
        title_hidden: native,
        titlebar_transparent: native,
        fullsize_content_view: native,
    }
}

#[cfg(not(target_os = "macos"))]
fn native_title_bar(_native: bool) -> iced::window::settings::PlatformSpecific {
    super::window_platform_specific()
}
