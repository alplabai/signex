//! Colours built from channels: the one place chrome code makes a colour
//! from numbers (colour maths, a scrim, a stored 8-bit colour).

use iced::Color;

/// Black at `alpha` (a scrim, or a shade composited toward black).
pub fn black_at(alpha: f32) -> Color {
    Color::from_rgba(0.0, 0.0, 0.0, alpha)
}

/// An opaque colour from 0..=1 channels.
pub const fn opaque(r: f32, g: f32, b: f32) -> Color {
    Color::from_rgb(r, g, b)
}

/// A colour from 0..=1 channels and alpha.
pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color::from_rgba(r, g, b, a)
}

/// An opaque colour from 8-bit channels.
pub const fn opaque8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// A colour from 8-bit channels and an 8-bit alpha.
pub fn from_bytes(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a as f32 / 255.0)
}

/// The draw style a headless frame is drawn with: text in `text_color`.
pub fn renderer_style(text_color: Color) -> iced::advanced::renderer::Style {
    iced::advanced::renderer::Style { text_color }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The renderer style carries the text colour it was given.
    #[test]
    fn the_renderer_style_carries_its_text_colour() {
        assert_eq!(renderer_style(Color::WHITE).text_color, Color::WHITE);
    }

    /// Black keeps only its alpha.
    #[test]
    fn black_at_sets_the_alpha() {
        assert_eq!(black_at(0.25), Color::from_rgba(0.0, 0.0, 0.0, 0.25));
    }

    /// An 8-bit alpha of 255 is fully opaque.
    #[test]
    fn full_byte_alpha_is_opaque() {
        assert_eq!(from_bytes(255, 0, 0, 255), Color::from_rgb(1.0, 0.0, 0.0));
        assert_eq!(opaque8(0, 255, 0), Color::from_rgb(0.0, 1.0, 0.0));
        assert_eq!(opaque(0.0, 0.0, 1.0), rgba(0.0, 0.0, 1.0, 1.0));
    }
}
