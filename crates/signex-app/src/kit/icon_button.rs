//! The square icon button of mockup v16's `.ib`: a 24 px ghost button with a
//! glyph tinted in the secondary ink, or the faint ink while it is inert.

use iced::widget::svg::{self, Handle};
use iced::widget::{container, svg as svg_widget};
use iced::{Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

use super::button::ghost;
use super::metrics::{ICON_BUTTON_GLYPH, ICON_BUTTON_SIZE};
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// A 24 px icon button; inert (faint glyph) without `on_press`.
pub fn icon_button<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    glyph: Handle,
    on_press: Option<M>,
) -> Element<'a, M> {
    let ink = if on_press.is_some() {
        ti(tokens.text_secondary)
    } else {
        resolve(tokens).ink4
    };
    let icon = svg_widget(glyph)
        .width(ICON_BUTTON_GLYPH)
        .height(ICON_BUTTON_GLYPH)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        });
    icon_button_of(tokens, icon, on_press)
}

/// The same 24 px button around an icon the caller already built (a glyph
/// with its own tint); inert without `on_press`.
pub fn icon_button_of<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    icon: svg::Svg<'a>,
    on_press: Option<M>,
) -> Element<'a, M> {
    let face = container(icon)
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    signex_widgets::button(face)
        .width(ICON_BUTTON_SIZE)
        .height(ICON_BUTTON_SIZE)
        .padding(0)
        .style(ghost(tokens))
        .on_press_maybe(on_press)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The button is a 24 px square in both Graphite themes.
    #[test]
    fn the_icon_button_is_a_square_of_the_kit_size() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let button = icon_button::<()>(&t, crate::icons::icon_chrome_arrow_up(id), Some(()));
            let size = root_size(button, iced::Size::new(200.0, 100.0));
            assert_eq!(
                (size.width, size.height),
                (ICON_BUTTON_SIZE, ICON_BUTTON_SIZE)
            );
        }
    }
}
