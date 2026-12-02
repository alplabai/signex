//! The icon button of mockup v16's `.ib`: a 24px quiet square holding a 12px
//! glyph in the ink, a hover wash, and the muted ink while it is off. The
//! caller wraps it in a [`tooltip`](super::tooltip) that names it.

use iced::widget::{button, container, svg};
use iced::{Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

use super::button::ghost;
use super::metrics::{ICON_BUTTON_GLYPH, ICON_BUTTON_SIZE};
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// A quiet icon button showing `glyph`; `on_press` `None` draws it off.
pub fn icon_button<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    glyph: svg::Handle,
    on_press: Option<M>,
) -> Element<'a, M> {
    let ink = if on_press.is_some() {
        ti(tokens.text)
    } else {
        resolve(tokens).ink4
    };
    let glyph = svg(glyph)
        .width(ICON_BUTTON_GLYPH)
        .height(ICON_BUTTON_GLYPH)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        });
    button(
        container(glyph)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(ICON_BUTTON_SIZE)
    .height(ICON_BUTTON_SIZE)
    .padding(0)
    .on_press_maybe(on_press)
    .style(ghost(tokens))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{messages_on_click_at, root_size};
    use signex_types::theme::{ThemeId, theme_tokens};

    fn glyph() -> svg::Handle {
        crate::icons::icon_plus(ThemeId::GraphiteDark)
    }

    /// The button is a 24px square in both themes.
    #[test]
    fn the_icon_button_is_24_square() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let size = root_size(icon_button(&t, glyph(), Some(1u8)), iced::Size::new(100.0, 100.0));
            assert!(
                (size.width - 24.0).abs() < 0.5 && (size.height - 24.0).abs() < 0.5,
                "{id:?} {size:?}"
            );
        }
    }

    /// A press sends the message; an off button sends nothing.
    #[test]
    fn an_off_button_sends_nothing() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let window = iced::Size::new(100.0, 100.0);
        let centre = iced::Point::new(12.0, 12.0);
        let on = messages_on_click_at(icon_button(&t, glyph(), Some(7u8)), window, None, centre);
        assert_eq!(on, vec![7]);
        let off =
            messages_on_click_at(icon_button::<u8>(&t, glyph(), None), window, None, centre);
        assert!(off.is_empty(), "{off:?}");
    }
}
