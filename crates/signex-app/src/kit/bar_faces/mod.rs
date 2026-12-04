//! The faces and lengths of the bars: the status bar and its popovers, the
//! tab strip, the menu bar, the Active Bar and the start screen. Each face
//! takes ready colours, so a bar names what it draws (`flat_swap`,
//! `popover`) instead of building a style by hand. [`lengths`] holds the
//! lengths and paddings, [`button_faces`] the button faces and
//! [`frame_faces`] the container and text-input faces; all are re-exported
//! here.

use iced::Color;

pub mod button_faces;
pub mod frame_faces;
pub mod lengths;

pub use button_faces::*;
pub use frame_faces::*;
pub use lengths::*;

/// The edge of a selection filter chip in an editor's Active Bar.
pub const FILTER_CHIP_EDGE: Color = Color::from_rgb8(0xE7, 0x8B, 0x2A);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_chip_edge_keeps_its_value() {
        assert_eq!(FILTER_CHIP_EDGE, Color::from_rgba8(0xE7, 0x8B, 0x2A, 1.0));
    }
}
