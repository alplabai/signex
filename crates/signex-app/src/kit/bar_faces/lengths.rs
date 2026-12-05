//! The lengths and paddings of the bars, in the board status mock's pixels
//! ([`PX`]) or on the spacing scale.

use iced::Padding;

use crate::kit::inset;
use crate::styles::{Spacing, TypeScale};

const SP: Spacing = Spacing::DEFAULT;

/// One pixel of the board status mock at the default type scale.
pub const PX: f32 = TypeScale::DEFAULT.body / 12.0;
/// The gap inside a popover row (4 mock px).
pub const POP_GAP: f32 = 4.0 * PX;
/// The wide gap inside a popover row (8 mock px).
pub const POP_GAP_WIDE: f32 = 8.0 * PX;
/// The gap between the two lines of a two-line row (1 mock px).
pub const POP_LINE_GAP: f32 = PX;
/// The vertical padding of a popover row (2 mock px).
pub const POP_ROW_PAD_Y: f32 = 2.0 * PX;
/// A popover button's side padding (8 mock px).
pub const POP_BUTTON_PAD_X: f32 = 8.0 * PX;
/// A popover button's top and bottom padding (3 mock px).
pub const POP_BUTTON_PAD_Y: f32 = 3.0 * PX;
/// The side padding of a popover group heading (6 mock px).
pub const POP_HEAD_PAD_X: f32 = 6.0 * PX;
/// Small step plus half the hairline step.
pub const STEP_S_HALF: f32 = SP.s + SP.xs / 2.0;
/// Medium step plus half the hairline step.
pub const STEP_M_HALF: f32 = SP.m + SP.xs / 2.0;
/// Large step plus half the hairline step.
pub const STEP_L_HALF: f32 = SP.l + SP.xs / 2.0;
/// Twice the hairline step.
pub const STEP_XS_DOUBLE: f32 = SP.xs * 2.0;
/// A key cap's side padding in the grid popover.
pub const KEY_CAP_SIDE: f32 = SP.s + 1.0;
/// The top and bottom padding of a status readout.
pub const READOUT_PAD_Y: f32 = 1.0;
/// The top and bottom padding of a status bar pill.
pub const BAR_PILL_PAD_Y: f32 = 1.5;
/// The side padding of a status bar pill (narrower than a list box's
/// `list_box::PILL_PAD_X`).
pub const BAR_PILL_PAD_X: f32 = 6.0;
/// The side padding of the Panels button.
pub const PANELS_PAD_X: f32 = 10.0;
/// The top and bottom padding of a start screen page.
pub const PAGE_PAD_Y: f32 = 40.0;
/// A hint's side padding.
pub const HINT_PAD_X: f32 = 8.0;
/// A hint's top and bottom padding.
pub const HINT_PAD_Y: f32 = 3.0;
/// The gap between the menu bar's roots.
pub const MENU_ROOT_GAP: f32 = 1.0;
/// The padding and gap of a tile preview's cell.
pub const TILE_CELL_PAD: f32 = 4.0;
/// The gap between the lines of a tile preview's cell.
pub const TILE_LINE_GAP: f32 = 2.0;
/// The radius of a tile preview's cell.
pub const TILE_CELL_RADIUS: f32 = 3.0;
/// The padding of a tile preview's card.
pub const TILE_CARD_PAD: f32 = 8.0;
/// The gap between a tile preview's parts.
pub const TILE_CARD_GAP: f32 = 6.0;
/// The radius of a tile preview's card.
pub const TILE_CARD_RADIUS: f32 = 6.0;
/// The radius of a layer colour swatch in a footprint editor's bar.
pub const LAYER_SWATCH_RADIUS: f32 = 2.0;
/// The radius of the sketch dimension field.
pub const DIMENSION_FIELD_RADIUS: f32 = 2.0;
/// The line space of a menu root bar.
pub const MENU_BAR_PAD_Y: f32 = 1.0;

/// `[1.5, 6.0]`: a status pill.
pub fn pill_pad() -> Padding {
    inset::xy(BAR_PILL_PAD_X, BAR_PILL_PAD_Y)
}

/// `[1.5, 10.0]`: the Panels button.
pub fn panels_pad() -> Padding {
    inset::xy(PANELS_PAD_X, BAR_PILL_PAD_Y)
}

/// A status readout `x` wide on each side, one px above and below.
pub fn readout_pad(x: f32) -> Padding {
    inset::xy(x, READOUT_PAD_Y)
}

/// A status pill padded `x` on each side.
pub fn pill_pad_x(x: f32) -> Padding {
    inset::xy(x, BAR_PILL_PAD_Y)
}

/// A hint's padding (3 by 8).
pub fn hint_pad() -> Padding {
    inset::xy(HINT_PAD_X, HINT_PAD_Y)
}

/// A popover row padded `x` on each side.
pub fn pop_row_pad(x: f32) -> Padding {
    inset::xy(x, POP_ROW_PAD_Y)
}

/// A popover button's padding.
pub fn pop_button_pad() -> Padding {
    inset::xy(POP_BUTTON_PAD_X, POP_BUTTON_PAD_Y)
}

/// A popover text field's padding.
pub fn pop_field_pad() -> Padding {
    inset::xy(POP_GAP, POP_LINE_GAP)
}

/// A popover group heading's padding.
pub fn pop_head_pad() -> Padding {
    inset::horizontal(POP_HEAD_PAD_X)
}

/// A key cap's padding in the grid popover.
pub fn key_cap_pad() -> Padding {
    inset::xy(KEY_CAP_SIDE, READOUT_PAD_Y)
}

/// A start screen page's padding, `x` on each side.
pub fn page_pad(x: f32) -> Padding {
    inset::xy(x, PAGE_PAD_Y)
}

/// The menu bar's padding.
pub fn menu_bar_pad() -> Padding {
    inset::xy(SP.s, MENU_BAR_PAD_Y)
}

/// A tile preview cell's padding.
pub fn tile_cell_pad() -> Padding {
    Padding::new(TILE_CELL_PAD)
}

/// A tile preview card's padding.
pub fn tile_card_pad() -> Padding {
    Padding::new(TILE_CARD_PAD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paddings_keep_their_values() {
        assert_eq!(pill_pad(), Padding::from([1.5, 6.0]));
        assert_eq!(panels_pad(), Padding::from([1.5, 10.0]));
        assert_eq!(readout_pad(SP.s), Padding::from([1.0, SP.s]));
        assert_eq!(hint_pad(), Padding::from([3.0, 8.0]));
        assert_eq!(pop_row_pad(5.0), Padding::from([2.0 * PX, 5.0]));
        assert_eq!(pop_button_pad(), Padding::from([3.0 * PX, 8.0 * PX]));
        assert_eq!(pop_field_pad(), Padding::from([PX, 4.0 * PX]));
        assert_eq!(pop_head_pad(), Padding::from([0.0, 6.0 * PX]));
        assert_eq!(key_cap_pad(), Padding::from([1.0, SP.s + 1.0]));
        assert_eq!(page_pad(7.0), Padding::from([40.0, 7.0]));
        assert_eq!(menu_bar_pad(), Padding::from([1.0, SP.s]));
        assert_eq!(tile_cell_pad(), Padding::from(4.0));
        assert_eq!(tile_card_pad(), Padding::from(8.0));
    }

    #[test]
    fn the_steps_keep_their_values() {
        assert_eq!(STEP_S_HALF, SP.s + SP.xs / 2.0);
        assert_eq!(STEP_M_HALF, SP.m + SP.xs / 2.0);
        assert_eq!(STEP_L_HALF, SP.l + SP.xs / 2.0);
        assert_eq!(STEP_XS_DOUBLE, SP.xs * 2.0);
        assert_eq!(POP_GAP, 4.0 * PX);
        assert_eq!(POP_GAP_WIDE, 8.0 * PX);
    }
}
