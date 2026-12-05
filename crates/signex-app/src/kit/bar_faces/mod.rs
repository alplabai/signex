//! The faces and lengths of the bars: the status bar and its popovers, the
//! tab strip, the menu bar, the Active Bar and the start screen. Each face
//! takes ready colours, so a bar names what it draws (`flat_swap`,
//! `popover`) instead of building a style by hand. [`lengths`] holds the
//! lengths and paddings, [`controls`] the button faces and
//! [`frame_faces`] the container and text-input faces; all are re-exported
//! here.

use iced::Color;
use signex_types::theme::ThemeTokens;

pub mod controls;
pub mod frame_faces;
pub mod lengths;

pub use controls::*;
pub use frame_faces::*;
pub use lengths::*;

/// The edge of a selection filter chip in an editor's Active Bar: the
/// theme accent.
pub fn filter_chip_edge(tokens: &ThemeTokens) -> Color {
    crate::kit::chrome_faces::paint::theme_color(tokens.accent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The chip edge is each theme's accent token, not a fixed colour.
    #[test]
    fn the_filter_chip_edge_follows_the_theme_accent() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let a = tokens.accent;
            assert_eq!(
                filter_chip_edge(&tokens),
                Color::from_rgba8(a.r, a.g, a.b, f32::from(a.a) / 255.0),
                "{id:?}"
            );
        }
        let mut other = theme_tokens(ThemeId::GraphiteDark);
        other.accent = signex_types::theme::Color {
            r: 0x20,
            g: 0x60,
            b: 0xC0,
            a: 255,
        };
        assert_eq!(filter_chip_edge(&other), Color::from_rgb8(0x20, 0x60, 0xC0));
    }
}
