//! The Graphite colours the schematic canvas reads from the chrome tokens:
//! the sheet-frame line, the selection halo, the ERC marker inks and a
//! variant's own value.

use iced::Color;
use signex_types::theme::ThemeTokens;

use crate::kit::canvas_ink::CanvasInk;
use crate::render_config::to_iced;
use crate::styles::tokens::resolve;

/// Alpha of the selection halo's `accent_soft` fill, so the part under it
/// still reads.
pub const HALO_FILL_ALPHA: f32 = 0.5;

/// Chrome-token colours the Graphite canvas draws with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphiteCanvasInk {
    /// Sheet frame and title-block lines.
    pub line_strong: Color,
    /// Selection halo outline.
    pub accent: Color,
    /// Selection halo fill (before [`HALO_FILL_ALPHA`]).
    pub accent_soft: Color,
    /// ERC warning marker.
    pub warn: Color,
    /// ERC error marker.
    pub err: Color,
    /// ERC info marker, the kit's [`CanvasInk::erc_info`].
    pub info: Color,
    /// A value the active variant gives a part (#3140): the accent text the
    /// Variant Manager outlines its selected cell in.
    pub variant_value: Color,
}

impl GraphiteCanvasInk {
    /// The canvas inks of `tokens`.
    #[must_use]
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        let r = resolve(tokens);
        Self {
            line_strong: r.line_strong,
            accent: to_iced(&tokens.accent),
            accent_soft: r.accent_soft,
            warn: to_iced(&tokens.warning),
            err: to_iced(&tokens.error),
            info: CanvasInk::from_tokens(tokens).erc_info,
            variant_value: r.accent_text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn rgb(r: u8, g: u8, b: u8) -> Color {
        to_iced(&signex_types::theme::Color::new(r, g, b, 255))
    }

    /// Each ink is the theme's value, written out: Graphite Light's err
    /// #A8301F and warn #8A5A10, Graphite Dark's #F2A093 and #E8C97A, and
    /// the ERC info blue in both.
    #[test]
    fn the_inks_are_the_token_colours() {
        let light = GraphiteCanvasInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight));
        assert_eq!(light.line_strong, rgb(0xDC, 0xD9, 0xD1));
        assert_eq!(light.err, rgb(0xA8, 0x30, 0x1F));
        assert_eq!(light.warn, rgb(0x8A, 0x5A, 0x10));
        assert_eq!(light.info, Color::from_rgb(0.30, 0.55, 0.85));
        let dark = GraphiteCanvasInk::from_tokens(&theme_tokens(ThemeId::GraphiteDark));
        assert_eq!(dark.err, rgb(0xF2, 0xA0, 0x93));
        assert_eq!(dark.warn, rgb(0xE8, 0xC9, 0x7A));
        assert_eq!(dark.info, Color::from_rgb(0.30, 0.55, 0.85));
    }
}
