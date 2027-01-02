use super::*;

/// Load the 256×256 PNG bundled by `installer/build-icons.sh` into an
/// [`iced::window::Icon`]. When `has_bundled_icon` isn't set (i.e. the PNG
/// hasn't been generated yet) this returns `None` and the window opens with
/// the platform default icon.
pub(in crate::app) fn bundled_window_icon() -> Option<iced::window::Icon> {
    #[cfg(has_bundled_icon)]
    {
        let bytes: &[u8] = include_bytes!("../../../assets/brand/generated/signex-256.png");
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        iced::window::icon::from_rgba(img.into_raw(), w, h).ok()
    }
    #[cfg(not(has_bundled_icon))]
    {
        None
    }
}

/// The Linux app id (Wayland `app_id`, X11 `WM_CLASS`) of every window. It
/// names the installed `signex.desktop`, where the desktop takes the name and
/// icon it shows in the window switcher and dock.
// shortcut: a rebranded binary (`Branding::binary_name`) still reports
// `signex`; take the id from the branding once one ships its own .desktop.
#[cfg(target_os = "linux")]
pub(in crate::app) const LINUX_APP_ID: &str = "signex";

/// The platform settings every window opens with: on Linux, the app id.
pub(in crate::app) fn window_platform_specific() -> iced::window::settings::PlatformSpecific {
    #[cfg(target_os = "linux")]
    {
        iced::window::settings::PlatformSpecific {
            application_id: LINUX_APP_ID.to_owned(),
            ..Default::default()
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        iced::window::settings::PlatformSpecific::default()
    }
}

/// The main window's title: the version, and how many documents have
/// unsaved changes. Plain text, since the OS draws it.
pub(in crate::app) fn main_window_title(i18n: &signex_i18n::I18n, dirty_count: usize) -> String {
    i18n.message_plain(
        signex_i18n::ids::CHROME_WINDOW_TITLE,
        &[
            ("version", env!("CARGO_PKG_VERSION").into()),
            ("count", dirty_count.into()),
        ],
    )
}

// `selection_slot_from_key` moved to `app/dispatch/input.rs` with its
// only consumer when the keyboard branches left the subscription (#557).

#[cfg(test)]
mod boot_tests;
#[cfg(test)]
mod chooser_subscription_tests;
#[cfg(test)]
mod column_resize_subscription_tests;
#[cfg(test)]
mod default_dock_tests;
mod drag_events;
mod first_run_tour;
#[cfg(test)]
pub(in crate::app) use first_run_tour::first_run_tour_boot;
#[cfg(test)]
mod held_escape_subscription_tests;
mod main_window;
mod new;
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) use new::desktop_admission;
mod seeded_record;
#[cfg(test)]
mod seeded_record_tests;
pub(crate) mod standalone_journal;
#[cfg(test)]
mod standalone_journal_tests;
#[cfg(test)]
mod submenu_hover_subscription_tests;
mod subscription;
pub(crate) use subscription::modal_overlay_id;
mod window_subscriptions;

impl Signex {
    /// Default size of the unified Export PDF / Print Preview modal.
    /// Both `view_print_preview` (in-window) and the detached-window
    /// path read from these so resizing the modal happens in one
    /// place instead of two duplicated literals.
    pub(super) const PDF_MODAL_W: f32 = 1180.0;
    pub(super) const PDF_MODAL_H: f32 = 760.0;

    pub fn title(&self, id: iced::window::Id) -> String {
        title(self, id)
    }

    /// The interface scale every window lays out at, on top of the OS
    /// display scale (#1228). Read from the committed pref: the Preferences
    /// draft only takes effect on Save.
    pub fn scale_factor(&self, _id: iced::window::Id) -> f32 {
        scale_factor(self, _id)
    }

    pub fn theme(&self, id: iced::window::Id) -> Option<Theme> {
        theme(self, id)
    }

    /// The effective theme, carrying the saved Selected-option look for the
    /// styles that see only the `Theme` (the same look as [`Self::tokens_for`]).
    fn resolve_theme(&self) -> Theme {
        resolve_theme(self)
    }

    /// Map a ThemeId to an iced::Theme with a properly tuned palette.
    pub(crate) fn id_to_iced_theme(id: ThemeId) -> Theme {
        id_to_iced_theme(id)
    }
}

fn title(app: &Signex, id: iced::window::Id) -> String {
    // A detached modal is its own OS window with a native title bar:
    // name it after the dialog so the taskbar / window switcher can
    // tell it from the main window.
    if let Some(super::state::WindowKind::DetachedModal(modal)) = app.ui_state.windows.get(&id) {
        // The dialog's own name, no application suffix: the notice
        // names itself, the rest read "Quit Signex", "Rename", ...
        if *modal == super::state::ModalId::ErrorNotice
            && let Some(notice) = app.document_view.error_notice.as_ref()
        {
            return notice.title_text(&app.ui_state.i18n);
        }
        return app.detached_modal_title(*modal);
    }
    main_window_title(&app.ui_state.i18n, app.unsaved_file_count())
}

fn scale_factor(app: &Signex, _id: iced::window::Id) -> f32 {
    app.ui_state.ui_scale
}

fn theme(app: &Signex, id: iced::window::Id) -> Option<Theme> {
    let theme = app.resolve_theme();
    // A dialog in its own window draws flat (the OS window is the frame).
    if matches!(
        app.ui_state.windows.get(&id),
        Some(super::state::WindowKind::DetachedModal(_))
    ) {
        let paper = crate::styles::ti(app.document_view.panel_ctx.tokens.paper);
        return Some(crate::styles::dialog_window_theme(&theme, paper));
    }
    Some(theme)
}

fn resolve_theme(app: &Signex) -> Theme {
    crate::styles::selected_look::with_selected_look(
        Signex::id_to_iced_theme(app.ui_state.effective_theme_id()),
        app.ui_state.selected_segment,
    )
}

fn id_to_iced_theme(id: ThemeId) -> Theme {
    crate::kit::view_faces::graphite_theme(id)
}
