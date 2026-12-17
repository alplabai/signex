//! Chrome colours made from numbers: a theme token as an iced colour, a
//! scrim or a shade composited toward black, and the result of colour maths
//! over token colours (`styles::tokens`). Data colours (a canvas palette, a
//! stored stroke colour) are converted where they are drawn, not here.

use iced::Color;

/// A theme token colour as an iced colour (8-bit channels, 0..=1 alpha).
#[inline]
pub fn theme_color(c: signex_types::theme::Color) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a as f32 / 255.0)
}

/// Black at `alpha` (a scrim, or a shade composited toward black).
pub fn black_at(alpha: f32) -> Color {
    Color::from_rgba(0.0, 0.0, 0.0, alpha)
}

/// An opaque colour from 0..=1 channels computed by colour maths over token
/// colours (a blend, an OKLab mix).
pub const fn opaque_rgb(r: f32, g: f32, b: f32) -> Color {
    Color::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A token colour keeps its channels; its 8-bit alpha becomes 0..=1.
    #[test]
    fn a_theme_colour_scales_its_alpha() {
        let c = signex_types::theme::Color {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        };
        assert_eq!(theme_color(c), Color::from_rgb(1.0, 0.0, 0.0));
    }

    /// Black keeps only its alpha.
    #[test]
    fn black_at_sets_the_alpha() {
        assert_eq!(black_at(0.25), Color::from_rgba(0.0, 0.0, 0.0, 0.25));
    }

    /// An opaque colour has full alpha.
    #[test]
    fn an_opaque_rgb_has_full_alpha() {
        assert_eq!(
            opaque_rgb(0.0, 0.0, 1.0),
            Color::from_rgba(0.0, 0.0, 1.0, 1.0)
        );
    }
}
