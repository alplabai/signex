//! What of the extensions' chrome the person sees (#4039): which of their
//! panels are shown, which full-window surface is on screen, which title
//! bar items are hidden and, for those items, which page the main window
//! shows. Read from the model after each update, like the
//! active context, and handed to every view hook through `ViewContext`.

use super::{DocumentReader, ExtensionHost, Page, ViewContext};
use crate::app::Signex;
use crate::panels::PanelKind;

/// The keys of the extensions' panels on screen, the surface on screen and
/// the title bar items hidden, as last read.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ShownChrome {
    pub(super) panels: Vec<&'static str>,
    pub(super) surface: Option<&'static str>,
    /// The title bar items whose view hides them (#4039).
    pub(super) hidden_items: Vec<&'static str>,
    /// The page the main window shows, read by the title bar items only
    /// (#4039).
    pub(super) page: Page,
}

impl ExtensionHost {
    /// Keep what is on screen now.
    fn observe_shown(&mut self, now: ShownChrome) {
        self.shown = now;
    }

    /// Keep the title bar items hidden now; the open popover of one of them
    /// closes.
    fn observe_hidden_items(&mut self, hidden: Vec<&'static str>) {
        if self.open_item.is_some_and(|open| hidden.contains(&open)) {
            self.open_item = None;
        }
        self.shown.hidden_items = hidden;
    }
}

impl Signex {
    /// Read which extension panels and which surface are on screen after an
    /// update, then which title bar items are hidden. Reads nothing when no
    /// extension is installed.
    pub(crate) fn sync_extension_chrome(&mut self) {
        sync_extension_chrome(self)
    }

    /// The view context a title bar item and its popover are drawn with:
    /// the window's theme and language and the open documents (#4039).
    pub(crate) fn title_bar_view_context(&self) -> ViewContext<'_> {
        title_bar_view_context(self)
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
    // The one decision of whether the Start screen is up, the one its
    // clock and row menu follow.
    let page = if app.start_screen_shown() {
        Page::Home
    } else {
        Page::Editor
    };
    app.extensions.observe_shown(ShownChrome {
        panels,
        surface,
        hidden_items: Vec::new(),
        page,
    });
    // A panel hidden under the pointer sends no exit (#4151).
    app.extensions.forget_pointer_off_screen();
    // The items read the panels and the surface just kept.
    let hidden = hidden_title_bar_items(app);
    app.extensions.observe_hidden_items(hidden);
}

/// The keys of the title bar items whose view hides them now.
fn hidden_title_bar_items(app: &Signex) -> Vec<&'static str> {
    let cx = app.title_bar_view_context();
    app.extensions
        .title_bar_items()
        .into_iter()
        .filter(|item| item.is_hidden(cx))
        .map(|item| item.key)
        .collect()
}

fn title_bar_view_context(app: &Signex) -> ViewContext<'_> {
    ViewContext::new(
        &app.document_view.panel_ctx.tokens,
        app.ui_state.i18n.as_ref(),
        app.extensions.agent_connections(),
    )
    .with_documents(DocumentReader::of(app))
    .with_text_scale(app.ui_state.text_scale)
}
