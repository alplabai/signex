//! The one inset of a panel and of a dialog body, so every surface keeps the
//! same edge distance: `--sp-m` at the sides (`.secbody`, `.tools`, `.dh`),
//! the `.tools` top and the `.secbody` bottom, and the dialog's outer
//! `--sp-xl`.

use iced::Padding;

use super::metrics::{INSET_BOTTOM, INSET_TOP, PANE_SCROLL_ROOM, PANEL_SIDE_INSET};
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
/// the scroller's own edges, so the strip and the rows under it start and end
/// at the same x.
pub fn pane_edges() -> Padding {
    Padding {
        left: PANEL_SIDE_INSET,
        right: PANEL_SIDE_INSET + PANE_SCROLL_ROOM,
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

/// Padding of a dialog body.
pub fn dialog() -> Padding {
    Padding::new(SP.xl)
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

    /// `xy` pads x at the sides and y above and below, like `[y, x]`.
    #[test]
    fn xy_pads_both_axes() {
        assert_eq!(xy(3.0, 5.0), Padding::from([5.0, 3.0]));
        assert_eq!(xy(3.0, 0.0), horizontal(3.0));
    }
}
