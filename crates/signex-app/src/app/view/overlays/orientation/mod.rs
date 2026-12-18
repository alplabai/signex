//! The orientation tile and the Home View button (mockup row 194) on the
//! main window's canvas. Home is a one-button pill one small gap left of
//! the zoom pill at the bottom right. On a board the tile sits at the
//! bottom left, at the zoom pill's inset, and shows where +X and +Y point;
//! a sheet has no tile (#3474). A board has no zoom pill layer of its own,
//! so this layer draws the board's pill too, all of it above the layer
//! strip. Placement and behaviour: `docs/PCB_TOOLS.md`, "Orientation tile
//! and Home View".

mod axes;
#[cfg(test)]
mod tests;
mod tile;

use iced::widget::Stack;
use iced::{Element, Length, Rectangle};
use signex_gfx::view_rotation::ViewRotation;
use signex_i18n::{menu_ids, t};
use signex_types::schematic::PageOrigin;

use super::zoom_pill::{EDGE_GAP, ZoomPillCanvas, pill_origin};
use super::*;
use crate::canvas::zoom_pill::{home_size, pill_size};
use axes::{ScreenAxes, board_caption};

/// What the main window's canvas shows, as the tile reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::app::view) enum ViewOrientation {
    /// A board in 2D, turned and mirrored by `rotation`; `tile_shown` is its
    /// View Options eye.
    Board {
        rotation: ViewRotation,
        tile_shown: bool,
    },
    /// A sheet, its Y counted from `origin`.
    Sheet { origin: PageOrigin },
}

impl ViewOrientation {
    pub fn axes(self) -> ScreenAxes {
        match self {
            Self::Board { rotation, .. } => ScreenAxes::of_board(rotation),
            Self::Sheet { origin } => ScreenAxes::of_sheet(origin),
        }
    }

    /// The tile's caption row: a board's turn and flip; a sheet has none.
    pub fn caption(self, i18n: &signex_i18n::I18n) -> Option<signex_i18n::Localized> {
        match self {
            Self::Board { rotation, .. } => {
                board_caption(i18n, rotation.degrees(), rotation.is_mirrored())
            }
            Self::Sheet { .. } => None,
        }
    }

    /// Whether the tile shows: a board's View Options eye. A sheet has a
    /// fixed origin and never turns, so it has none (#3474).
    pub fn tile_shown(self) -> bool {
        match self {
            Self::Board { tile_shown, .. } => tile_shown,
            Self::Sheet { .. } => false,
        }
    }

    /// Whether the view is turned or flipped, exactly when the tile has a
    /// caption row. Only the tests read it since the Home pill lost its away
    /// dot (D15); removable in kit3a1's dead-code pass.
    #[cfg(test)]
    pub fn away_from_home(self, i18n: &signex_i18n::I18n) -> bool {
        self.caption(i18n).is_some()
    }
}

/// Where each part of the corner cluster goes, in window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::app::view) struct ClusterRects {
    pub pill: Rectangle,
    pub home: Rectangle,
    /// `None` while the tile is hidden.
    pub tile: Option<Rectangle>,
}

/// The cluster against `canvas`: the zoom pill where it always sits, Home a
/// small gap to its left, the tile (`tile`: its outer size when it shows,
/// [`tile_size`]) in the bottom-left corner at the pill's inset, its bottom
/// on the pill's (#3474).
pub(in crate::app::view) fn cluster_rects(
    canvas: Rectangle,
    tile: Option<(f32, f32)>,
) -> ClusterRects {
    let (pill_w, pill_h) = pill_size();
    let (pill_x, pill_y) = pill_origin(canvas);
    let pill = Rectangle::new(
        iced::Point::new(pill_x, pill_y),
        iced::Size::new(pill_w, pill_h),
    );
    let (home_w, home_h) = home_size();
    let home = Rectangle::new(
        iced::Point::new(pill_x - SP.s - home_w, pill_y),
        iced::Size::new(home_w, home_h),
    );
    let tile = tile.map(|(w, h)| {
        Rectangle::new(
            iced::Point::new(canvas.x + EDGE_GAP, pill_y + pill_h - h),
            iced::Size::new(w, h),
        )
    });
    ClusterRects { pill, home, tile }
}

impl Signex {
    /// What the main window's canvas shows: a board in 2D or a sheet.
    /// `None` in any other window, on a board in 3D or in Board Sketch,
    /// and without a document.
    pub(in crate::app::view) fn view_orientation(
        &self,
        window_id: iced::window::Id,
    ) -> Option<ViewOrientation> {
        view_orientation(self, window_id)
    }

    /// The tile, the Home button and, on a board, the zoom pill. The layer
    /// spans the window and places them against the canvas of the size it is
    /// laid out at, as the sheet's zoom pill does (#2911).
    pub(in crate::app::view) fn canvas_orientation_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        canvas_orientation_overlay(self, window_id)
    }

    /// The part of `canvas` the cluster sits in: on a board that shows its
    /// layer strip, the canvas above the strip, so no overlay covers a
    /// layer tab (#3474).
    pub(in crate::app::view) fn cluster_canvas(
        &self,
        window_id: iced::window::Id,
        orientation: ViewOrientation,
        canvas: Rectangle,
    ) -> Rectangle {
        cluster_canvas(self, window_id, orientation, canvas)
    }

    fn orientation_cluster(
        &self,
        orientation: ViewOrientation,
        canvas: Rectangle,
    ) -> Element<'_, Message> {
        orientation_cluster(self, orientation, canvas)
    }
}

fn view_orientation(app: &Signex, window_id: iced::window::Id) -> Option<ViewOrientation> {
    if app.ui_state.main_window_id != Some(window_id) {
        return None;
    }
    if app.has_active_pcb() {
        if app.board_3d_in_view().is_some() || app.board_sketch_in_view().is_some() {
            return None;
        }
        let path = app.active_tab_path()?;
        return Some(ViewOrientation::Board {
            rotation: app.interaction_state.pcb_canvas.view_rotation(),
            tile_shown: app.pcb_layer_view(&path).orientation_tile_visible(),
        });
    }
    app.document_state
        .engine_for_window(window_id, &app.ui_state)?;
    let origin = app
        .interaction_state
        .canvas_for_window(window_id)
        .active_snapshot()
        .map_or_else(PageOrigin::default, |sheet| sheet.page.origin);
    Some(ViewOrientation::Sheet { origin })
}

fn canvas_orientation_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Element<'_, Message>> {
    let orientation = app.view_orientation(window_id)?;
    let layer = iced::widget::responsive(move |size: iced::Size| {
        let canvas = app.canvas_bounds_sized(None, (size.width, size.height));
        let canvas = app.cluster_canvas(window_id, orientation, canvas);
        app.orientation_cluster(orientation, canvas)
    });
    Some(layer.boxed())
}

fn cluster_canvas(
    app: &Signex,
    window_id: iced::window::Id,
    orientation: ViewOrientation,
    canvas: Rectangle,
) -> Rectangle {
    let strip_shown = matches!(orientation, ViewOrientation::Board { .. })
        && app.shows_pcb_layer_strip()
        && app
            .pcb_for_window(window_id)
            .is_some_and(|board| !board.layers.is_empty());
    if strip_shown {
        above_layer_strip(canvas)
    } else {
        canvas
    }
}

fn orientation_cluster(
    app: &Signex,
    orientation: ViewOrientation,
    canvas: Rectangle,
) -> Element<'_, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = &app.ui_state.i18n;
    let caption = orientation.caption(i18n);
    let on_board = matches!(orientation, ViewOrientation::Board { .. });
    let hint = if on_board {
        menu_ids::HOME_VIEW_HINT_BOARD
    } else {
        menu_ids::HOME_VIEW_HINT_SHEET
    };
    let labels = tile_labels(i18n);
    let tile_size = tile::tile_size(orientation.axes(), &labels, caption.as_ref());
    let rects = cluster_rects(canvas, orientation.tile_shown().then_some(tile_size));
    let home = crate::canvas::zoom_pill::home_view(
        tokens,
        crate::icons::icon_chrome_home(app.ui_state.theme_id),
        Message::Ui(UiMsg::HomeViewRequested),
        t!(i18n, hint).into(),
    );
    let mut layers: Stack<Element<'_, Message>> = Stack::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(place(home, rects.home));
    if let Some(at) = rects.tile {
        let tile = tile::view(tokens, orientation.axes(), labels, caption);
        layers = layers.push(place(tile, at));
    }
    if on_board {
        // The sheet's pill (`zoom_pill.rs`), on the board's zoom.
        let zoom = app.interaction_state.pcb_canvas.zoom_percent();
        let pill = app.zoom_pill_at(zoom, ZoomPillCanvas::Board);
        layers = layers.push(place(pill, rects.pill));
    }
    layers.boxed()
}

/// The footprint editor's orientation tile (#3474): +X and +Y with no
/// caption, since the canvas never turns or flips. The editor places it in
/// its canvas's bottom-left corner, at its zoom pill's inset.
pub(crate) fn footprint_axis_tile<'a, M: 'a>(
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, M> {
    tile::view(tokens, ScreenAxes::of_footprint(), tile_labels(i18n), None)
}

/// The outer width of [`footprint_axis_tile`], so a control beside it in
/// the same corner can start clear of it.
pub(crate) fn footprint_axis_tile_width(i18n: &signex_i18n::I18n) -> f32 {
    tile::tile_size(ScreenAxes::of_footprint(), &tile_labels(i18n), None).0
}

/// The tile's +X and +Y labels.
fn tile_labels(i18n: &signex_i18n::I18n) -> [String; 2] {
    [
        t!(i18n, menu_ids::ORIENTATION_TILE_X).into_string(),
        t!(i18n, menu_ids::ORIENTATION_TILE_Y).into_string(),
    ]
}

/// The outer size of the tile `orientation` shows.
pub(in crate::app::view) fn tile_size_of(
    orientation: ViewOrientation,
    i18n: &signex_i18n::I18n,
) -> (f32, f32) {
    let caption = orientation.caption(i18n);
    tile::tile_size(orientation.axes(), &tile_labels(i18n), caption.as_ref())
}

/// The insets (left, top, right, bottom) of the tile's drawing inside its
/// card, from containers laid out by `layout_probe::lay_out_containers`;
/// `None` when no tile was laid out.
#[cfg(test)]
pub(crate) fn tile_glyph_insets(containers: &[(iced::widget::Id, Rectangle)]) -> Option<[f32; 4]> {
    let bounds = |id: &'static str| {
        let id = iced::widget::Id::new(id);
        containers
            .iter()
            .find(|(found, _)| *found == id)
            .map(|(_, b)| *b)
    };
    let card = bounds(tile::TILE_ID)?;
    let glyph = bounds(tile::GLYPH_ID)?;
    Some([
        glyph.x - card.x,
        glyph.y - card.y,
        card.x + card.width - (glyph.x + glyph.width),
        card.y + card.height - (glyph.y + glyph.height),
    ])
}

/// `canvas` without the layer strip along its bottom.
pub(in crate::app::view) fn above_layer_strip(canvas: Rectangle) -> Rectangle {
    let strip = crate::app::view::pcb_strip::STRIP_HEIGHT;
    Rectangle {
        height: (canvas.height - strip).max(0.0),
        ..canvas
    }
}

/// `element` at `at` on the window-wide layer.
fn place<'a>(element: Element<'a, Message>, at: Rectangle) -> Element<'a, Message> {
    // The `Translate` spans the window; only the card may take the wheel.
    signex_widgets::Translate::new(super::scroll_guard(element), (at.x, at.y)).boxed()
}
