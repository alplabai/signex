//! The legends a sheet or board canvas shows in its bottom-left corner,
//! read in `view`: the installed extensions' (`crate::extension::points::
//! CanvasLegends`, #4150), one card per extension in install order, drawn by
//! `crate::kit::canvas_legend`. Pure: nothing here changes a legend.

use std::path::Path;

use iced::Element;
use iced::widget::{Widget as _, svg};
use signex_i18n::RenderTranslatable;

use crate::app::{Message, Signex};
use crate::canvas_marks::MarkInk;
use crate::extension::points::LegendIcon;
use crate::kit::canvas_legend::{
    CornerWidget, LegendCorners, LegendGlyph, LegendRow, canvas_legend, canvas_legend_clear_of,
};

impl Signex {
    /// The legend cards on the document at `path`, in the window's language
    /// and the theme's inks; empty when no extension shows one there.
    pub(crate) fn canvas_legend_rows(&self, path: Option<&Path>) -> Vec<LegendRow<'static>> {
        canvas_legend_rows(self, path)
    }

    /// The legend layer of the canvas showing `path`: the cards in its
    /// bottom-left corner, or an empty layer, so the canvas stack keeps its
    /// shape. Nothing in it takes a press.
    pub(crate) fn canvas_legend(&self, path: Option<&Path>) -> Element<'_, Message> {
        canvas_legend_layer(self, path)
    }

    /// The legend layer of the sheet `window_id` shows.
    pub(crate) fn sheet_canvas_legend(&self, window_id: iced::window::Id) -> Element<'_, Message> {
        sheet_canvas_legend(self, window_id)
    }

    /// The legend layer of the board `window_id` shows.
    pub(crate) fn board_canvas_legend(&self, window_id: iced::window::Id) -> Element<'_, Message> {
        board_canvas_legend(self, window_id)
    }
}

fn canvas_legend_rows(app: &Signex, path: Option<&Path>) -> Vec<LegendRow<'static>> {
    let Some(path) = path else {
        return Vec::new();
    };
    if app.extensions.is_empty() {
        return Vec::new();
    }
    let docs = &app.document_state;
    let document_key = |path: &Path| docs.document_path_key(path);
    let i18n = &app.ui_state.i18n;
    let ink = MarkInk::from_tokens(&app.document_view.panel_ctx.tokens);
    app.extensions
        .canvas_legends_on(path, &document_key)
        .map(|legend| LegendRow {
            glyph: match &legend.icon {
                LegendIcon::Svg(bytes) => LegendGlyph::Svg(svg::Handle::from_memory(*bytes)),
                LegendIcon::Swatch => LegendGlyph::Swatch,
            },
            text: legend.text.localized(i18n).into(),
            ink: ink.of(legend.tone).0,
        })
        .collect()
}

fn canvas_legend_layer<'a>(app: &'a Signex, path: Option<&Path>) -> Element<'a, Message> {
    legend_layer(app, path, LegendCorners::default())
}

/// The legend layer of the canvas showing `path`, clear of `corners`.
fn legend_layer<'a>(
    app: &'a Signex,
    path: Option<&Path>,
    corners: LegendCorners,
) -> Element<'a, Message> {
    let rows = app.canvas_legend_rows(path);
    if rows.is_empty() {
        return iced::widget::Space::new().boxed();
    }
    let tokens = &app.document_view.panel_ctx.tokens;
    let scale = app.ui_state.text_scale;
    if corners == LegendCorners::default() {
        return canvas_legend(tokens, scale, rows);
    }
    canvas_legend_clear_of(tokens, scale, rows, corners)
}

/// A canvas for reading the cluster's corners off `cluster_rects`. Its size
/// does not matter: the cluster is anchored to the canvas's bottom corners,
/// so a widget's size and edge gap are the same on any canvas.
fn probe_canvas() -> iced::Rectangle {
    iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 1000.0))
}

/// The zoom cluster in a canvas's bottom-right corner (#4191): Home and the
/// zoom pill, read off the cluster's own placement (`cluster_rects`), so the
/// legend keeps clear of both and cannot drift from them.
pub(super) fn zoom_cluster_corner() -> CornerWidget {
    let canvas = probe_canvas();
    let rects = super::overlays::zoom_cluster_rects(canvas, None);
    let right = rects.pill.x + rects.pill.width;
    CornerWidget {
        size: iced::Size::new(
            right - rects.home.x,
            rects.pill.height.max(rects.home.height),
        ),
        edge_gap: canvas.width - right,
    }
}

/// The orientation tile of `tile_size` in a board canvas's bottom-left
/// corner (#4350), read off `cluster_rects` as the cluster places it.
pub(super) fn orientation_tile_corner(tile_size: (f32, f32)) -> Option<CornerWidget> {
    let canvas = probe_canvas();
    let tile = super::overlays::zoom_cluster_rects(canvas, Some(tile_size)).tile?;
    Some(CornerWidget {
        size: tile.size(),
        edge_gap: canvas.height - (tile.y + tile.height),
    })
}

/// The corners the canvas `window_id` shows the cluster in: only a canvas
/// with a cluster, the main window's sheet or 2D board
/// (`view_orientation`), keeps its legend clear of it: Home and the pill in
/// the bottom-right corner, and a board's orientation tile, when shown, in
/// the bottom-left. Any other canvas, undocked or in Board Sketch, has none.
fn cluster_corners_of(app: &Signex, window_id: iced::window::Id) -> LegendCorners {
    if app.ui_state.main_window_id != Some(window_id) {
        return LegendCorners::default();
    }
    let Some(orientation) = app.view_orientation(window_id) else {
        return LegendCorners::default();
    };
    let tile = orientation
        .tile_shown()
        .then(|| super::overlays::orientation_tile_size(orientation, &app.ui_state.i18n));
    LegendCorners {
        bottom_right: Some(zoom_cluster_corner()),
        bottom_left: tile.and_then(orientation_tile_corner),
    }
}

fn sheet_canvas_legend(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let path = app
        .document_state
        .sheet_path_for_window(window_id, &app.ui_state);
    legend_layer(
        app,
        path.map(|p| p.as_path()),
        cluster_corners_of(app, window_id),
    )
}

fn board_canvas_legend(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let path = app
        .undocked_pcb_path(window_id)
        .or_else(|| app.active_tab_path());
    legend_layer(app, path.as_deref(), cluster_corners_of(app, window_id))
}
