//! A square glyph from an SVG asset, optionally recoloured in one ink, and
//! the one-ink svg style itself.

use iced::widget::svg;
use iced::{Color, Element, Theme, Widget as _};

/// The svg style that repaints a glyph in `ink`.
pub fn glyph_ink(ink: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style + 'static {
    move |_: &Theme, _| svg::Style {
        color: Some(ink),
        ..svg::Style::default()
    }
}

/// `handle` drawn `side` px square in `ink`, as the svg widget itself (not
/// boxed, unlike [`svg_glyph`]) for a caller that boxes it or puts it in a
/// button.
pub fn svg_ink<'a>(handle: svg::Handle, side: f32, ink: Color) -> svg::Svg<'a> {
    svg(handle).width(side).height(side).style(glyph_ink(ink))
}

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

    /// The one-ink style paints its ink; the inked svg is a square of its
    /// side.
    #[test]
    fn the_ink_style_paints_its_ink_and_the_inked_svg_is_square() {
        let style = glyph_ink(Color::WHITE)(&Theme::Dark, svg::Status::Idle);
        assert_eq!(style.color, Some(Color::WHITE));
        let handle = svg::Handle::from_memory(SQUARE);
        let size = root_size::<()>(
            svg_ink(handle, 12.0, Color::BLACK).boxed(),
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
