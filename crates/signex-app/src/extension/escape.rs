//! What an extension's surface on screen answers to an Esc (#4039): the
//! full-window surface, or a shown dock panel. The host asks after its own
//! popovers, dialogs and menus; `docs/EXTENSION_API.md`, "Esc in a surface",
//! has the order.

use super::points::FullWindowSurfaceKind;
use super::{DocumentReader, ExtensionHost, ExtensionMsg, ViewContext};
use crate::app::{Message, Signex};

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

    /// The first answer to an Esc of a panel on screen, in install order,
    /// then in the order each extension added its panels. A panel that is
    /// not on screen is not asked.
    fn shown_panel_escape<'a>(&'a self, cx: ViewContext<'a>) -> Option<ExtensionMsg> {
        let cx = cx.with_context(self.context());
        self.installed.iter().find_map(|entry| {
            let cx = cx.with_shown(&self.shown, &entry.id);
            let panels = &entry.points.panels;
            panels
                .kinds()
                .filter(|kind| self.shown.panels.contains(&kind.key()))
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

    /// The message a shown extension panel sends for an Esc; `None` while a
    /// full-window surface is on screen or no shown panel takes it.
    pub(crate) fn extension_panel_escape(&self) -> Option<Message> {
        extension_panel_escape(self)
    }
}

/// The view context a surface or a panel is drawn with.
fn escape_cx(app: &Signex) -> ViewContext<'_> {
    let ctx = &app.document_view.panel_ctx;
    ViewContext::new(&ctx.tokens, &ctx.i18n)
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
    app.extensions
        .shown_panel_escape(escape_cx(app))
        .map(Message::Extension)
}
