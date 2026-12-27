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
    CornerWidget, LegendGlyph, LegendRow, canvas_legend, canvas_legend_clear_of,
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
    legend_layer(app, path, None)
}

/// The legend layer of the canvas showing `path`, clear of `corner` in
/// its bottom-right corner when there is one.
fn legend_layer<'a>(
    app: &'a Signex,
    path: Option<&Path>,
    corner: Option<CornerWidget>,
) -> Element<'a, Message> {
    let rows = app.canvas_legend_rows(path);
    if rows.is_empty() {
        return iced::widget::Space::new().boxed();
    }
    let tokens = &app.document_view.panel_ctx.tokens;
    let scale = app.ui_state.text_scale;
    match corner {
        Some(corner) => canvas_legend_clear_of(tokens, scale, rows, corner),
        None => canvas_legend(tokens, scale, rows),
    }
}

/// The zoom cluster in a canvas's bottom-right corner (#4191): Home and the
/// zoom pill, read off the cluster's own placement (`cluster_rects`), so the
/// legend keeps clear of both and cannot drift from them.
pub(super) fn zoom_cluster_corner() -> CornerWidget {
    let canvas = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(1000.0, 1000.0));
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

/// The zoom cluster's corner for the canvas `window_id` shows: the main
/// window draws the pill and Home over its canvas; an undocked window draws
/// neither.
fn cluster_corner_of(app: &Signex, window_id: iced::window::Id) -> Option<CornerWidget> {
    (app.ui_state.main_window_id == Some(window_id)).then(zoom_cluster_corner)
}

fn sheet_canvas_legend(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let path = app
        .document_state
        .sheet_path_for_window(window_id, &app.ui_state);
    legend_layer(
        app,
        path.map(|p| p.as_path()),
        cluster_corner_of(app, window_id),
    )
}

fn board_canvas_legend(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let path = app
        .undocked_pcb_path(window_id)
        .or_else(|| app.active_tab_path());
    legend_layer(app, path.as_deref(), cluster_corner_of(app, window_id))
}
