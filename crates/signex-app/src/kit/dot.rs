//! The colour dot of mockup v16 (`.dot`): a filled circle in a net or class
//! colour, or a hairline ring while the thing has no colour (`.dot.none`).

use iced::widget::{Space, container};
use iced::{Background, Border, Color, Element, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

use crate::styles::HAIRLINE;
use crate::styles::tokens::resolve;

/// A `side` px dot: filled with `color`, or a ring in the strong line colour
/// when `color` is `None`.
pub fn dot<'a, M: 'a>(tokens: &ThemeTokens, color: Option<Color>, side: f32) -> Element<'a, M> {
    let ring = resolve(tokens).line_strong;
    container(Space::new())
        .width(side)
        .height(side)
        .style(move |_: &Theme| container::Style {
            background: color.map(Background::Color),
            border: Border {
                color: ring,
                width: if color.is_some() { 0.0 } else { HAIRLINE },
                radius: (side / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{draw_pixels, root_size};
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The dot is a square of its side, and its centre shows its colour in
    /// both themes.
    #[test]
    fn the_dot_is_filled_with_its_colour() {
        let red = Color::from_rgb8(208, 64, 64);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let window = iced::Size::new(40.0, 40.0);
            let size = root_size(dot::<()>(&t, Some(red), 10.0), window);
            assert!((size.width - 10.0).abs() < 0.5 && (size.height - 10.0).abs() < 0.5);
            let pixels = draw_pixels(dot::<()>(&t, Some(red), 10.0), window);
            let at = (5 * 40 + 5) * 4;
            assert!(
                (pixels[at] as i32 - 208).abs() <= 2,
                "{id:?}: {:?}",
                &pixels[at..at + 3]
            );
        }
    }
}
