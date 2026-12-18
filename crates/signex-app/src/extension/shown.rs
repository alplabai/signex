//! What of the extensions' chrome the person sees (#4039): which of their
//! panels are shown and which full-window surface is on screen. Read from
//! the model after each update, like the active context, and handed to
//! every view hook through `ViewContext`.

use super::ExtensionHost;
use crate::app::Signex;
use crate::panels::PanelKind;

/// The keys of the extensions' panels on screen and the surface on screen,
/// as last read.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ShownChrome {
    pub(super) panels: Vec<&'static str>,
    pub(super) surface: Option<&'static str>,
}

impl ExtensionHost {
    /// Keep what is on screen now.
    fn observe_shown(&mut self, now: ShownChrome) {
        self.shown = now;
    }
}

impl Signex {
    /// Read which extension panels and which surface are on screen after an
    /// update. Reads nothing when no extension is installed.
    pub(crate) fn sync_extension_chrome(&mut self) {
        sync_extension_chrome(self)
    }
}

fn sync_extension_chrome(app: &mut Signex) {
    if app.extensions.is_empty() {
        return;
    }
    let panels = app
        .extensions
        .points()
        .flat_map(|points| points.panels.kinds())
        .filter(|kind| app.is_panel_on_screen(PanelKind::Extension(*kind)))
        .map(|kind| kind.key())
        .collect();
    let surface = app.full_window_surface().map(|kind| kind.key());
    app.extensions
        .observe_shown(ShownChrome { panels, surface });
}
