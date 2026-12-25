//! How wide a side dock may get (#2347): the canvas keeps a minimum width,
//! and a dock never gets so narrow that a property row's field has no room.

use super::{DockArea, PanelPosition};
use crate::panels::{PROPERTY_LABEL_WIDTH, PROPERTY_ROW_PAD_X, PanelKind};
use crate::styles::{Spacing, TypeScale};

const BODY: f32 = TypeScale::DEFAULT.body;

/// Width a fresh layout gives the left dock.
pub const DEFAULT_LEFT_DOCK_WIDTH: f32 = 240.0;
/// Width a fresh layout gives the right dock. The mockup draws it at 300 px;
/// with the 13 px Properties inset an X / Y pair needs about 311 px, so it
/// is the next 20 px step (#3473, docs/DECISIONS.md 2026-12-03). A saved
/// layout keeps the width it stored.
pub const DEFAULT_RIGHT_DOCK_WIDTH: f32 = 320.0;

impl DockArea {
    /// The width the user dragged the `side` dock to (#2395). Only a dock
    /// drag or a fresh layout changes it; the shown width is this fitted to
    /// the window each time, so a small window never shortens it for good.
    /// The bottom dock has none and reads 0.
    pub fn preferred_width(&self, side: PanelPosition) -> f32 {
        match side {
            PanelPosition::Left => self.preferred_left_width,
            PanelPosition::Right => self.preferred_right_width,
            PanelPosition::Bottom => 0.0,
        }
    }

    /// Record a dragged or loaded width for the `side` dock. A width that is
    /// not a positive finite number, or the bottom dock, is ignored.
    pub fn set_preferred_width(&mut self, side: PanelPosition, width: f32) {
        if !width.is_finite() || width <= 0.0 {
            return;
        }
        match side {
            PanelPosition::Left => self.preferred_left_width = width,
            PanelPosition::Right => self.preferred_right_width = width,
            PanelPosition::Bottom => {}
        }
    }

    /// Record a width the person dragged the `side` dock to: the preferred
    /// width, and the side's own for the rest of the session even at the
    /// default (#4152). Ignored as [`Self::set_preferred_width`] ignores it.
    /// A workspace snapshot clones the dock, so restoring one (leaving full
    /// window included) brings the mark back as it was when it was taken.
    pub fn set_dragged_width(&mut self, side: PanelPosition, width: f32) {
        if !width.is_finite() || width <= 0.0 {
            return;
        }
        self.set_preferred_width(side, width);
        match side {
            PanelPosition::Left => self.left_width_dragged = true,
            PanelPosition::Right => self.right_width_dragged = true,
            PanelPosition::Bottom => {}
        }
    }

    /// The width the `side` dock opens at (#4152): the width of the
    /// person's own when the side has one, else the widest width one of its
    /// panels asks for (`asked`, in px), else the fresh-layout default. A
    /// side has a width of its own once dragged this session, the default
    /// included, or once it is not the fresh-layout default (a layout that
    /// stored another width). The asked width is never stored, so a saved
    /// layout keeps what it held.
    pub fn opening_width(
        &self,
        side: PanelPosition,
        asked: impl Fn(PanelKind) -> Option<f32>,
    ) -> f32 {
        let own = self.preferred_width(side);
        let (default, dragged) = match side {
            PanelPosition::Left => (DEFAULT_LEFT_DOCK_WIDTH, self.left_width_dragged),
            PanelPosition::Right => (DEFAULT_RIGHT_DOCK_WIDTH, self.right_width_dragged),
            PanelPosition::Bottom => return own,
        };
        if dragged || own != default {
            return own;
        }
        self.panel_kinds(side)
            .iter()
            .filter_map(|kind| asked(*kind))
            .filter(|width| width.is_finite() && *width > 0.0)
            .reduce(f32::max)
            .unwrap_or(own)
    }
}

/// Resize handle drawn beside an open dock.
pub const DOCK_HANDLE: f32 = 5.0;

/// Narrowest the canvas may get from widening a side dock: 30 UI-font ems.
pub const MIN_CANVAS_WIDTH: f32 = BODY * 30.0;

/// Narrowest field a property row keeps: 6 UI-font ems.
const MIN_FIELD_WIDTH: f32 = BODY * 6.0;

/// What the pane scroller takes off a dock panel's width: the side inset on
/// both sides (K0) and the bar's room (#3473).
const PANE_CHROME: f32 =
    2.0 * crate::kit::metrics::PANEL_SIDE_INSET + crate::kit::metrics::PANE_SCROLL_ROOM;

/// Narrowest a side dock may be: the pane scroller's chrome, a property
/// row's fixed label column, its padding on both sides, the widest
/// label-to-field gap (`Spacing::m`) and the narrowest field.
pub const MIN_SIDE_DOCK_WIDTH: f32 = PANE_CHROME
    + PROPERTY_LABEL_WIDTH
    + 2.0 * PROPERTY_ROW_PAD_X as f32
    + Spacing::DEFAULT.m
    + MIN_FIELD_WIDTH;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_narrowest_dock_still_leaves_the_field_its_minimum() {
        let row_chrome = PANE_CHROME + PROPERTY_LABEL_WIDTH + 2.0 * PROPERTY_ROW_PAD_X as f32;
        let field = MIN_SIDE_DOCK_WIDTH - row_chrome - Spacing::DEFAULT.m;
        assert!(field >= BODY * 6.0 - 0.01, "field gets {field} px");
    }
}
