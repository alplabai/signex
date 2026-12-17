//! The main window's settings at boot.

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
