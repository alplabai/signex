//! A square glyph from an SVG asset, optionally recoloured in one ink.

use iced::widget::svg;
use iced::{Color, Element, Theme, Widget as _};

/// `handle` drawn `side` px square. `ink` repaints every path in one colour;
/// `None` keeps the asset's own colours (a multi-colour glyph).
pub fn svg_glyph<'a, M: 'a>(handle: svg::Handle, side: f32, ink: Option<Color>) -> Element<'a, M> {
    svg(handle)
        .width(side)
        .height(side)
        .style(move |_: &Theme, _| svg::Style {
            color: ink,
            ..Default::default()
        })
        .boxed()
}

/// `handle` drawn `side` px square in `tint(theme)` at `alpha` (a glyph
/// that greys while its action is off).
pub fn svg_glyph_by<'a, M: 'a>(
    handle: svg::Handle,
    side: f32,
    tint: fn(&Theme) -> Color,
    alpha: f32,
) -> Element<'a, M> {
    svg(handle)
        .width(side)
        .height(side)
        .style(move |theme: &Theme, _| svg::Style {
            color: Some(tint(theme).scale_alpha(alpha)),
            ..Default::default()
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;

    const SQUARE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><rect width="8" height="8"/></svg>"#;

    /// A glyph tinted by the theme is the same square.
    #[test]
    fn a_theme_tinted_glyph_is_a_square_of_its_side() {
        let handle = svg::Handle::from_memory(SQUARE);
        let size = root_size(
            svg_glyph_by::<()>(handle, 12.0, |_| Color::BLACK, 0.5),
            iced::Size::new(100.0, 100.0),
        );
        assert!((size.width - 12.0).abs() < 0.5 && (size.height - 12.0).abs() < 0.5);
    }

    /// The glyph is a square of its side, tinted or not.
    #[test]
    fn the_glyph_is_a_square_of_its_side() {
        for ink in [None, Some(Color::BLACK)] {
            let handle = svg::Handle::from_memory(SQUARE);
            let size = root_size(
                svg_glyph::<()>(handle, 12.0, ink),
                iced::Size::new(100.0, 100.0),
            );
            assert!((size.width - 12.0).abs() < 0.5 && (size.height - 12.0).abs() < 0.5);
        }
    }
}
