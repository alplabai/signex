//! The one inset of a panel and of a dialog body, so every surface keeps the
//! same edge distance: `--sp-m` at the sides (`.secbody`, `.tools`, `.dh`),
//! the `.tools` top and the `.secbody` bottom, and the dialog's outer
//! `--sp-xl`.

use iced::Padding;

use super::metrics::{INSET_BOTTOM, INSET_TOP};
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
        assert_eq!((p.left, p.right), (8.7, 8.7));
        assert_eq!((p.top, p.bottom), (6.0, 6.0));
        assert_eq!(panel_sides().top, 0.0);
        assert_eq!(dialog(), Padding::new(17.5));
    }
}
