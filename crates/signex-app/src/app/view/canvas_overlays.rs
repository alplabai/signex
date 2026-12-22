//! The overlays a sheet or board canvas draws, read in `view`: the
//! installed extensions' (`crate::extension::points::CanvasOverlays`). Pure:
//! nothing here changes an overlay.

use std::path::Path;

use crate::app::Signex;
use crate::canvas_overlays::OverlayLayer;

impl Signex {
    /// The overlays on the document at `path`, in the window's language and
    /// the theme's inks; `None` when nothing overlays it.
    pub(crate) fn canvas_overlay_layer(&self, path: Option<&Path>) -> Option<OverlayLayer> {
        canvas_overlay_layer(self, path)
    }

    /// The overlays on the sheet `window_id` shows.
    pub(crate) fn sheet_overlay_layer(&self, window_id: iced::window::Id) -> Option<OverlayLayer> {
        sheet_overlay_layer(self, window_id)
    }

    /// The overlays on the board `window_id` shows.
    pub(crate) fn board_overlay_layer(&self, window_id: iced::window::Id) -> Option<OverlayLayer> {
        board_overlay_layer(self, window_id)
    }
}

fn canvas_overlay_layer(app: &Signex, path: Option<&Path>) -> Option<OverlayLayer> {
    let path = path?;
    if app.extensions.is_empty() {
        return None;
    }
    let docs = &app.document_state;
    let document_key = |path: &Path| docs.document_path_key(path);
    OverlayLayer::of(
        app.extensions.canvas_overlays_on(path, &document_key),
        &app.ui_state.i18n,
        &app.document_view.panel_ctx.tokens,
    )
}

fn sheet_overlay_layer(app: &Signex, window_id: iced::window::Id) -> Option<OverlayLayer> {
    let path = app
        .document_state
        .sheet_path_for_window(window_id, &app.ui_state);
    app.canvas_overlay_layer(path.map(|p| p.as_path()))
}

fn board_overlay_layer(app: &Signex, window_id: iced::window::Id) -> Option<OverlayLayer> {
    let path = app
        .undocked_pcb_path(window_id)
        .or_else(|| app.active_tab_path());
    app.canvas_overlay_layer(path.as_deref())
}
