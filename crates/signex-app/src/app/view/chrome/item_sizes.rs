//! How wide each title bar item is this frame (#4039). A square item is
//! [`ITEM_W`], or the control width it was added with; an item sized to its
//! content adds its text, and a split item its menu arrow. As a window with
//! items narrows, room runs out in this order: the search field leaves the
//! window's centre and moves left, it shrinks to [`SEARCH_TEXT_MIN_W`], the
//! items drop their text (back to their squares), the field shrinks
//! further, and it becomes its button. The search also becomes its button,
//! at any step, wherever its room is below its measured minimum (#4153).
//! Beside the button the items show their text wherever it fits next to the
//! button rather than next to a field ([`ItemSizes::lay_out`]).

use super::TS;
use super::graphite::{
    CLUSTER_PAD, SEARCH_TEXT_MIN_W, SearchSlot, search_button_clears_menu, search_button_slot,
    search_geometry, search_geometry_within, search_room,
};
use super::items::{ITEM_GAP, ITEM_W};
use super::search_field::SearchButton;
use crate::extension::{TitleBarItem, TitleBarItemShape, ViewContext};
use crate::styles::{ChromeMetrics, HAIRLINE};

/// Side of a split item's arrow glyph: the 14 px icon size (#4171).
pub(super) const ARROW_GLYPH: f32 = 14.0;
/// Room either side of the arrow glyph.
pub(super) const ARROW_PAD: f32 = 4.0;
/// Width of a split item's menu arrow: the divider's hairline, then the
/// glyph with [`ARROW_PAD`] either side, 23 px (#4171).
pub(super) const ARROW_W: f32 = HAIRLINE + ARROW_PAD + ARROW_GLYPH + ARROW_PAD;
/// Room after a content-sized item's text (#4171).
pub(super) const TEXT_PAD_R: f32 = 8.0;
/// Room from a content-sized item's frame to its 14 px icon (#4171).
pub(super) const ICON_LEAD: f32 = 8.0;
/// Room from a content-sized item's icon to its text (#4171).
pub(super) const ICON_GAP: f32 = 5.0;
/// Side of the icon a default control draws, centred in its square.
const ICON: f32 = 14.0;
/// Size of a content-sized item's text.
pub(super) const ITEM_TEXT_SIZE: f32 = TS.body;

/// Width of the control's cell in an item of `shape`: the control width
/// the item was added with, else [`ITEM_W`].
pub(super) fn control_w(shape: TitleBarItemShape) -> f32 {
    shape.control_width().map_or(ITEM_W, f32::from)
}

/// Height of an item of `shape` drawn as its control alone: as high as the
/// control width it was added with, or as its width when round, else the
/// text-field height.
pub(super) fn square_h(shape: TitleBarItemShape) -> f32 {
    if shape.is_round() {
        return control_w(shape);
    }
    shape
        .control_width()
        .map_or(ChromeMetrics::DEFAULT.field, f32::from)
}

/// Width of the cell the control is centred in while the item shows its
/// text: the control's square less what the 14 px icon's own margins give
/// up, so the icon sits [`ICON_GAP`] from either edge of the cell (24 for
/// the default 28 px square). Never narrower than the 14 px icon with
/// [`ICON_GAP`] either side, so a narrow control width never clips the
/// icon (#4171).
pub(super) fn text_cell_w(shape: TitleBarItemShape) -> f32 {
    (control_w(shape) - (ITEM_W - ICON) + 2.0 * ICON_GAP).max(ICON + 2.0 * ICON_GAP)
}

/// Room before the control's cell while the item shows its text, so the
/// icon starts [`ICON_LEAD`] from the frame.
pub(super) const TEXT_CELL_LEAD: f32 = ICON_LEAD - ICON_GAP;

/// Width of an item of `shape` whose text, when shown, is `text_w` wide;
/// `None` draws no text. With the text: 8 + 14 + 5 + text + 8, the text
/// plus 35 for the default control (#4171); without it the square.
pub(super) fn item_width(shape: TitleBarItemShape, text_w: Option<f32>) -> f32 {
    let square = control_w(shape);
    let body = text_w.map_or(square, |w| {
        TEXT_CELL_LEAD + text_cell_w(shape) + w + TEXT_PAD_R
    });
    if shape.is_split() {
        body + ARROW_W
    } else {
        body
    }
}

/// One item as the budget sees it: its shape and, for an item sized to its
/// content, the measured width of its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ItemMeasure {
    pub shape: TitleBarItemShape,
    pub text_w: Option<f32>,
}

impl ItemMeasure {
    /// `item` with its text as it reads in `cx` now (#4039) measured in
    /// `font`, rounded up to a pixel; no narrower than its shape's minimum
    /// text.
    pub(super) fn of<'a>(item: TitleBarItem<'a>, cx: ViewContext<'a>, font: iced::Font) -> Self {
        let measure =
            |text: String| crate::dock::measure::text_width_in(&text, ITEM_TEXT_SIZE, font).ceil();
        let min_w = item
            .shape
            .min_text()
            .map_or(0.0, |id| measure(cx.i18n.message(id, &[]).into_string()));
        let text_w = item
            .text(cx)
            .map(|shown| measure(shown.into_string()).max(min_w));
        Self {
            shape: item.shape,
            text_w,
        }
    }
}

/// The items' widths this frame, in order, and whether they show text.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ItemSizes {
    widths: Vec<f32>,
    with_text: bool,
}

impl ItemSizes {
    /// `items` drawn with their text, or without it.
    pub(super) fn of(items: &[ItemMeasure], with_text: bool) -> Self {
        let widths = items
            .iter()
            .map(|item| item_width(item.shape, item.text_w.filter(|_| with_text)))
            .collect();
        Self { widths, with_text }
    }

    /// `items` sized for a `window_w` window whose search slot also clears
    /// `leading_w`, `trailing_w` (the window controls and the unsaved pill)
    /// and a `menu_w` menu row: with their text while the room for the
    /// search field beside them is still at least [`SEARCH_TEXT_MIN_W`],
    /// otherwise without. The field's own measured minimum plays no part
    /// here: it only decides when the search becomes its button (#4153).
    pub(super) fn fit(
        items: &[ItemMeasure],
        window_w: f32,
        leading_w: f32,
        trailing_w: f32,
        menu_w: f32,
    ) -> Self {
        let full = Self::of(items, true);
        if items.iter().all(|item| item.text_w.is_none()) {
            return full;
        }
        let room = search_room(window_w, leading_w, trailing_w + full.total(), menu_w);
        if room >= SEARCH_TEXT_MIN_W {
            full
        } else {
            Self::of(items, false)
        }
    }

    /// `items` and the search for a `window_w` window that also holds
    /// `leading_w`, `trailing_w` and a `menu_w` menu row, the field being
    /// at least `field_min_w`. While the search is the field the items are
    /// sized by [`Self::fit`]; once it is `button`, the items keep their
    /// text wherever the button with its gap still clears the menu row
    /// beside them. Whether the search is the field never depends on that,
    /// so each width has one layout and the field never comes back.
    pub(super) fn lay_out(
        items: &[ItemMeasure],
        window_w: f32,
        leading_w: f32,
        trailing_w: f32,
        menu_w: f32,
        field_min_w: f32,
        button: SearchButton,
    ) -> (Self, SearchSlot) {
        let fitted = Self::fit(items, window_w, leading_w, trailing_w, menu_w);
        let slot = fitted.search_slot(window_w, leading_w, trailing_w, menu_w, field_min_w, button);
        if matches!(slot, SearchSlot::Field { .. }) {
            return (fitted, slot);
        }
        let full = Self::of(items, true);
        let beside = trailing_w + full.total();
        if search_button_clears_menu(window_w, leading_w, beside, menu_w, button) {
            let slot = search_button_slot(window_w, beside, button);
            return (full, slot);
        }
        (fitted, slot)
    }

    /// Where the search goes beside these items in a `window_w` window that
    /// also holds `leading_w`, `trailing_w` and a `menu_w` menu row, the
    /// field being at least `field_min_w`. Once the items dropped their text
    /// the field stays at most [`SEARCH_TEXT_MIN_W`], so it never widens as
    /// the window narrows; a field whose minimum is wider than that is the
    /// search button there (#4153), so the search never comes back as a
    /// field after it collapsed. While the items show their text (and
    /// without items) this is [`search_geometry`] beside them.
    pub(super) fn search_slot(
        &self,
        window_w: f32,
        leading_w: f32,
        trailing_w: f32,
        menu_w: f32,
        field_min_w: f32,
        button: SearchButton,
    ) -> SearchSlot {
        let trailing_w = trailing_w + self.total();
        if self.with_text {
            return search_geometry(window_w, leading_w, trailing_w, menu_w, field_min_w, button);
        }
        if field_min_w > SEARCH_TEXT_MIN_W {
            return search_button_slot(window_w, trailing_w, button);
        }
        search_geometry_within(
            window_w,
            leading_w,
            trailing_w,
            menu_w,
            SEARCH_TEXT_MIN_W,
            field_min_w,
            button,
        )
    }

    /// Room the items take in the right cluster, each with its gap.
    pub(super) fn total(&self) -> f32 {
        self.widths.iter().map(|w| w + ITEM_GAP).sum()
    }

    /// Width of item `index`.
    pub(super) fn width(&self, index: usize) -> f32 {
        self.widths.get(index).copied().unwrap_or(ITEM_W)
    }

    /// Whether the items sized to their content show their text.
    pub(super) fn with_text(&self) -> bool {
        self.with_text
    }

    /// Distance from the window's right edge to the right edge of item
    /// `index`, with `trailing_w` of window controls.
    pub(super) fn right_inset(&self, index: usize, trailing_w: f32) -> f32 {
        let after: f32 = self
            .widths
            .iter()
            .skip(index + 1)
            .map(|w| w + ITEM_GAP)
            .sum();
        trailing_w + CLUSTER_PAD + after
    }
}
