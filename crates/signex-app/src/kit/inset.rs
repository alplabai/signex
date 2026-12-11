//! The one inset of a panel and of a dialog body, so every surface keeps the
//! same edge distance: `--sp-m` at the sides (`.secbody`, `.tools`, `.dh`),
//! the `.tools` top and the `.secbody` bottom, and the dialog's outer
//! `--sp-xl`.

use iced::Padding;

use super::metrics::{
    INSET_BOTTOM, INSET_TOP, PANEL_SIDE_INSET, STATUS_PILL_PAD_X, STATUS_PILL_PAD_Y, TAG_PAD_Y,
    VALUE_BOX_PAD_X, VALUE_BOX_PAD_Y,
};
use crate::styles::Spacing;

const SP: Spacing = Spacing::DEFAULT;

/// Padding of a panel body.
pub fn panel() -> Padding {
    Padding {
        top: INSET_TOP,
        right: SP.m,
        bottom: INSET_BOTTOM,
        left: SP.m,
    }
}

/// Padding of a panel body inside [`super::pane_scroll`], which already
/// keeps the side insets and the scrollbar's room: only the top and the
/// bottom are left.
pub fn panel_scrolled() -> Padding {
    Padding {
        left: 0.0,
        right: 0.0,
        ..panel()
    }
}

/// Padding for a fixed strip above a [`super::pane_scroll`] (a table header):
/// the scroller's own edges while nothing scrolls. Put the strip and the
/// pane in [`super::pane_head::headed_pane`], which takes the bar's room off
/// the strip while the pane scrolls, so the strip and the rows under it start
/// and end at the same x either way (#3844).
pub fn pane_edges() -> Padding {
    Padding {
        left: PANEL_SIDE_INSET,
        right: PANEL_SIDE_INSET,
        ..Padding::ZERO
    }
}

/// Padding of a panel body's sides only: for rows that bring their own
/// vertical rhythm.
pub fn panel_sides() -> Padding {
    Padding {
        right: SP.m,
        left: SP.m,
        ..Padding::ZERO
    }
}

/// Padding of `x` at the left and right only, none above or below.
pub fn horizontal(x: f32) -> Padding {
    Padding {
        right: x,
        left: x,
        ..Padding::ZERO
    }
}

/// Padding of `y` above and below only, none at the sides: a row inside a
/// pane keeps its side inset from the pane, not from itself.
pub fn vertical(y: f32) -> Padding {
    Padding {
        top: y,
        bottom: y,
        ..Padding::ZERO
    }
}

/// Padding of a read-only value box in a Properties row.
pub fn value_box() -> Padding {
    Padding {
        top: VALUE_BOX_PAD_Y,
        bottom: VALUE_BOX_PAD_Y,
        right: VALUE_BOX_PAD_X,
        left: VALUE_BOX_PAD_X,
    }
}

/// Padding of the card a value box's tooltip shows (the extra-small step
/// above and below, [`VALUE_BOX_PAD_X`] at the sides).
pub fn value_tip() -> Padding {
    Padding {
        top: SP.xs,
        bottom: SP.xs,
        right: VALUE_BOX_PAD_X,
        left: VALUE_BOX_PAD_X,
    }
}

/// Padding of a status pill in a Properties row.
pub fn status_pill() -> Padding {
    Padding {
        top: STATUS_PILL_PAD_Y,
        bottom: STATUS_PILL_PAD_Y,
        right: STATUS_PILL_PAD_X,
        left: STATUS_PILL_PAD_X,
    }
}

/// Padding of a read-only tag (a net name): [`TAG_PAD_Y`] above and below,
/// the small step at the sides.
pub fn tag() -> Padding {
    Padding {
        top: TAG_PAD_Y,
        bottom: TAG_PAD_Y,
        right: SP.s,
        left: SP.s,
    }
}

/// A pad table's data row: `PAD_ROW_PAD_Y` above and below, the panel step
/// at the sides.
pub fn pad_row() -> Padding {
    xy(SP.m, super::metrics::PAD_ROW_PAD_Y)
}

/// A line of a tight list: [`super::metrics::STEP_XS_HALF`] above and
/// below, `x` at the sides.
pub fn tight_line(x: f32) -> Padding {
    xy(x, super::metrics::STEP_XS_HALF)
}

/// Padding of `x` at the left and right and `y` above and below: a cell or
/// a pill that keeps its own inset.
pub fn xy(x: f32, y: f32) -> Padding {
    Padding {
        top: y,
        right: x,
        bottom: y,
        left: x,
    }
}

/// Padding of a drop-down list in a Properties row: the extra-small step
/// above and below, [`VALUE_BOX_PAD_X`] at the sides.
pub fn picker() -> Padding {
    xy(VALUE_BOX_PAD_X, SP.xs)
}

/// Padding of a small action button in a Properties row.
pub fn action() -> Padding {
    xy(super::metrics::ACTION_PAD_X, super::metrics::ACTION_PAD_Y)
}

/// Padding of a dialog body.
pub fn dialog() -> Padding {
    Padding::new(SP.xl)
}

/// A small ghost button's padding (a popover's close, a "Show all").
pub fn compact_button() -> Padding {
    xy(
        super::metrics::COMPACT_BUTTON_PAD_X,
        super::metrics::COMPACT_BUTTON_PAD_Y,
    )
}

/// [`compact_button`] a little taller (a popover's Reset, Clear).
pub fn compact_button_tall() -> Padding {
    xy(
        super::metrics::COMPACT_BUTTON_PAD_X,
        super::metrics::COMPACT_BUTTON_TALL_PAD_Y,
    )
}

/// A one-glyph step button (a column's move arrows): sides only.
pub fn stepper() -> Padding {
    horizontal(super::metrics::STEPPER_PAD_X)
}

/// An item of a small menu card.
pub fn menu_item() -> Padding {
    xy(
        super::metrics::MENU_ITEM_PAD_X,
        super::metrics::MENU_ITEM_PAD_Y,
    )
}

/// The edge inside a small menu card.
pub fn menu_card() -> Padding {
    Padding::new(super::metrics::MENU_CARD_PAD)
}

/// An outlined action button (an empty state's "Clear filters").
pub fn outline_action() -> Padding {
    xy(
        super::metrics::OUTLINE_ACTION_PAD_X,
        super::metrics::OUTLINE_ACTION_PAD_Y,
    )
}

/// The card a part's details open with.
pub fn detail_card() -> Padding {
    Padding::new(super::metrics::DETAIL_CARD_PAD)
}

#[cfg(test)]
mod list_insets_tests {
    use super::*;

    #[test]
    fn the_components_list_insets_keep_their_values() {
        assert_eq!(compact_button(), Padding::from([1.0, 6.0]));
        assert_eq!(compact_button_tall(), Padding::from([2.0, 6.0]));
        assert_eq!(stepper(), Padding::from([0.0, 4.0]));
        assert_eq!(menu_item(), Padding::from([5.0, 10.0]));
        assert_eq!(menu_card(), Padding::new(4.0));
        assert_eq!(outline_action(), Padding::from([3.0, 8.0]));
        assert_eq!(detail_card(), Padding::new(10.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sides are the medium step, the top and bottom the mockup's 6px,
    /// and a dialog pads by the extra-large step.
    #[test]
    fn the_insets_follow_the_mockup() {
        let p = panel();
        // The steps are the mockup's 8.7 and 17.5 px scaled to the default
        // base (8.727 and 17.45), so they compare within a tenth.
        assert!((p.left - 8.7).abs() < 0.1 && (p.right - 8.7).abs() < 0.1);
        assert_eq!((p.top, p.bottom), (6.0, 6.0));
        assert_eq!(panel_sides().top, 0.0);
        assert!((dialog().left - 17.5).abs() < 0.1);
        assert_eq!(dialog(), Padding::new(SP.xl));
    }

    /// The Properties value box, its tip, the status pill and the tag keep
    /// the paddings the Properties rows drew by hand.
    #[test]
    fn the_properties_insets_keep_their_values() {
        assert_eq!(value_box(), Padding::from([3.0, 6.0]));
        assert_eq!(value_tip(), Padding::from([SP.xs, 6.0]));
        assert_eq!(status_pill(), Padding::from([2.0, 8.0]));
        assert_eq!(tag(), Padding::from([1.0, SP.s]));
    }

    /// The picker and the action keep the paddings the rows drew by hand.
    #[test]
    fn the_picker_and_the_action_keep_their_values() {
        assert_eq!(picker(), Padding::from([SP.xs, 6.0]));
        assert_eq!(action(), Padding::from([2.0, 8.0]));
    }

    /// The pad table's row and a tight list line keep their paddings.
    #[test]
    fn the_pad_table_insets_keep_their_values() {
        assert_eq!(pad_row(), Padding::from([3.0, SP.m]));
        assert_eq!(tight_line(SP.s), Padding::from([SP.xs / 2.0, SP.s]));
    }

    /// `xy` pads x at the sides and y above and below, like `[y, x]`.
    #[test]
    fn xy_pads_both_axes() {
        assert_eq!(xy(3.0, 5.0), Padding::from([5.0, 3.0]));
        assert_eq!(xy(3.0, 0.0), horizontal(3.0));
    }
}
