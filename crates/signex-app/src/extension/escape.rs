//! What an extension's surface on screen answers to an Esc (#4039): the
//! full-window surface, or a shown dock panel. The host asks after its own
//! popovers, dialogs and menus; `docs/EXTENSION_API.md`, "Esc in a surface",
//! has the order.

use super::points::FullWindowSurfaceKind;
use super::{DocumentReader, ExtensionHost, ExtensionMsg, ViewContext};
use crate::app::{Message, Signex, WindowKind};
use crate::panels::PanelKind;

impl ExtensionHost {
    /// The answer of the full-window surface `kind` to an Esc.
    fn full_window_escape<'a>(
        &'a self,
        kind: FullWindowSurfaceKind,
        cx: ViewContext<'a>,
    ) -> Option<ExtensionMsg> {
        let cx = cx.with_context(self.context());
        self.installed.iter().find_map(|entry| {
            let view = entry.points.full_window.view(kind.key())?;
            view.escape(cx.with_shown(&self.shown, &entry.id))
        })
    }

    /// The first answer to an Esc of the panels `asked` picks, in install
    /// order, then in the order each extension added its panels.
    fn panel_escape<'a>(
        &'a self,
        cx: ViewContext<'a>,
        asked: impl Fn(&'static str) -> bool,
    ) -> Option<ExtensionMsg> {
        let cx = cx.with_context(self.context());
        self.installed.iter().find_map(|entry| {
            let cx = cx.with_shown(&self.shown, &entry.id);
            let panels = &entry.points.panels;
            panels
                .kinds()
                .filter(|kind| asked(kind.key()))
                .find_map(|kind| panels.view(kind.key())?.escape(cx))
        })
    }
}

impl Signex {
    /// The message the full-window surface on screen sends for an Esc;
    /// `None` when none is on screen or it leaves the Esc to the host.
    pub(crate) fn full_window_escape(&self) -> Option<Message> {
        full_window_escape(self)
    }

    /// The message an extension panel shown in the main window sends for
    /// an Esc typed there; `None` while a full-window surface is on screen
    /// or no such panel takes it. A panel in a window of its own is that
    /// window's.
    pub(crate) fn extension_panel_escape(&self) -> Option<Message> {
        extension_panel_escape(self)
    }

    /// The message the extension panel detached into `window` sends for an
    /// Esc typed there; `None` when the window holds no extension panel or
    /// it does not take the Esc.
    pub(crate) fn extension_detached_panel_escape(
        &self,
        window: Option<iced::window::Id>,
    ) -> Option<Message> {
        extension_detached_panel_escape(self, window)
    }
}

/// The view context a surface or a panel is drawn with.
fn escape_cx(app: &Signex) -> ViewContext<'_> {
    let ctx = &app.document_view.panel_ctx;
    ViewContext::new(&ctx.tokens, &ctx.i18n).with_text_scale(ctx.text_scale)
}

/// The key of the extension panel detached into `kind`'s window, if any.
fn detached_key(kind: &WindowKind) -> Option<&'static str> {
    match kind {
        WindowKind::DetachedPanel(PanelKind::Extension(panel)) => Some(panel.key()),
        _ => None,
    }
}

fn full_window_escape(app: &Signex) -> Option<Message> {
    let kind = app.full_window_surface()?;
    // The surface reads the open documents, as it does when drawn.
    let cx = escape_cx(app).with_documents(DocumentReader::of(app));
    app.extensions
        .full_window_escape(kind, cx)
        .map(Message::Extension)
}

fn extension_panel_escape(app: &Signex) -> Option<Message> {
    if app.full_window_surface().is_some() {
        return None;
    }
    let shown = &app.extensions.shown.panels;
    let detached: Vec<&'static str> = app
        .ui_state
        .windows
        .values()
        .filter_map(detached_key)
        .collect();
    let in_main = |key: &'static str| shown.contains(&key) && !detached.contains(&key);
    app.extensions
        .panel_escape(escape_cx(app), in_main)
        .map(Message::Extension)
}

fn extension_detached_panel_escape(
    app: &Signex,
    window: Option<iced::window::Id>,
) -> Option<Message> {
    let key = detached_key(app.ui_state.windows.get(&window?)?)?;
    app.extensions
        .panel_escape(escape_cx(app), |asked| asked == key)
        .map(Message::Extension)
}
