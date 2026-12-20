//! How wide each title bar item is this frame (#4039). A square item is
//! [`ITEM_W`], or the control width it was added with; an item sized to its
//! content adds its text, and a split item its menu arrow. As a window with
//! items narrows, room runs out in this order: the search field leaves the
//! window's centre and moves left, it shrinks to [`SEARCH_TEXT_MIN_W`], the
//! items drop their text (back to their squares), the field shrinks
//! further, and it becomes its button.

use super::graphite::{
    CLUSTER_PAD, SEARCH_MAX_W, SEARCH_TEXT_MIN_W, SearchSlot, search_geometry,
    search_geometry_within,
};
use super::items::{ITEM_GAP, ITEM_W};
use super::{SP, TS};
use crate::extension::{TitleBarItem, TitleBarItemShape, ViewContext};
use crate::styles::ChromeMetrics;

/// Width of a split item's menu arrow.
pub(super) const ARROW_W: f32 = 16.0;
/// Room after a content-sized item's text.
pub(super) const TEXT_PAD_R: f32 = SP.m;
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

/// Width of an item of `shape` whose text, when shown, is `text_w` wide;
/// `None` draws no text.
pub(super) fn item_width(shape: TitleBarItemShape, text_w: Option<f32>) -> f32 {
    let square = control_w(shape);
    let body = text_w.map_or(square, |w| square + w + TEXT_PAD_R);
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
    /// and a `menu_w` menu row: with their text while the search field beside
    /// them is still at least [`SEARCH_TEXT_MIN_W`] wide, otherwise without.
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
        let slot = search_geometry(window_w, leading_w, trailing_w + full.total(), menu_w);
        match slot {
            SearchSlot::Field { w, .. } if w >= SEARCH_TEXT_MIN_W => full,
            _ => Self::of(items, false),
        }
    }

    /// Where the search goes beside these items in a `window_w` window that
    /// also holds `leading_w`, `trailing_w` and a `menu_w` menu row. Once
    /// the items dropped their text the field stays at most
    /// [`SEARCH_TEXT_MIN_W`], so it never widens as the window narrows.
    /// Without items this is [`search_geometry`].
    pub(super) fn search_slot(
        &self,
        window_w: f32,
        leading_w: f32,
        trailing_w: f32,
        menu_w: f32,
    ) -> SearchSlot {
        let max_w = if self.with_text {
            SEARCH_MAX_W
        } else {
            SEARCH_TEXT_MIN_W
        };
        search_geometry_within(
            window_w,
            leading_w,
            trailing_w + self.total(),
            menu_w,
            max_w,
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
