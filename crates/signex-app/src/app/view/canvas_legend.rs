//! The legends a sheet or board canvas shows in its bottom-left corner,
//! read in `view`: the installed extensions' (`crate::extension::points::
//! CanvasLegends`, #4150), one card per extension in install order, drawn by
//! `crate::kit::canvas_legend`. Pure: nothing here changes a legend.

use std::path::Path;

use iced::widget::{Widget as _, svg};
use iced::{Element, Rectangle, Size};
use signex_i18n::RenderTranslatable;

use super::overlays::corner_cluster_rects;
use crate::app::{Message, Signex};
use crate::canvas_marks::MarkInk;
use crate::extension::points::LegendIcon;
use crate::kit::canvas_legend::{LegendGlyph, LegendRow, canvas_legend, canvas_legend_clear_of};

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
    let rows = app.canvas_legend_rows(path);
    if rows.is_empty() {
        return iced::widget::Space::new().boxed();
    }
    let tokens = &app.document_view.panel_ctx.tokens;
    canvas_legend(tokens, app.ui_state.text_scale, rows)
}

/// The legend layer of `window_id`'s canvas showing `path`. Where the
/// window shows the corner cluster (the zoom pill and Home left of it: the
/// main window's sheet or 2D board, `view_orientation`), the cards keep
/// clear of it (#4191); elsewhere they are laid out as
/// [`canvas_legend_layer`] lays them out. A tiled main window's focused
/// pane is drawn by `view_center` and so takes this layer, against its own
/// canvas.
fn legend_on_canvas<'a>(
    app: &'a Signex,
    window_id: iced::window::Id,
    path: Option<&Path>,
) -> Element<'a, Message> {
    if app.view_orientation(window_id).is_none() {
        return canvas_legend_layer(app, path);
    }
    let rows = app.canvas_legend_rows(path);
    if rows.is_empty() {
        return iced::widget::Space::new().boxed();
    }
    let tokens = &app.document_view.panel_ctx.tokens;
    canvas_legend_clear_of(tokens, app.ui_state.text_scale, rows, corner_cluster_in)
}

/// The corner cluster on a canvas of `canvas` px, in the canvas's own
/// coordinates: one box from the Home button's left edge to the zoom
/// pill's right edge, where `cluster_rects` places the two.
fn corner_cluster_in(canvas: Size) -> Rectangle {
    let rects = corner_cluster_rects(Rectangle::with_size(canvas), None);
    rects.home.union(&rects.pill)
}

fn sheet_canvas_legend(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let path = app
        .document_state
        .sheet_path_for_window(window_id, &app.ui_state);
    legend_on_canvas(app, window_id, path.map(|p| p.as_path()))
}

fn board_canvas_legend(app: &Signex, window_id: iced::window::Id) -> Element<'_, Message> {
    let path = app
        .undocked_pcb_path(window_id)
        .or_else(|| app.active_tab_path());
    legend_on_canvas(app, window_id, path.as_deref())
}

#[cfg(test)]
#[path = "canvas_legend_pill_tests.rs"]
mod pill_tests;
