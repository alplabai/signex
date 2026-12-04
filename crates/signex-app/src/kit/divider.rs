//! The hairline: 1px of `line-soft`, across a panel or down a toolbar.

use iced::widget::{Space, container};
use iced::{Background, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

use super::metrics::DIVIDER_THICKNESS;
use crate::styles::tokens::resolve;

fn line(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let rule = resolve(tokens).line_soft;
    move |_: &Theme| container::Style {
        background: Some(Background::Color(rule)),
        ..container::Style::default()
    }
}

/// A full-width hairline.
pub fn horizontal<'a, M: 'a>(tokens: &ThemeTokens) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(DIVIDER_THICKNESS))
        .style(line(tokens))
        .boxed()
}

/// A full-height hairline.
pub fn vertical<'a, M: 'a>(tokens: &ThemeTokens) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fixed(DIVIDER_THICKNESS))
        .height(Length::Fill)
        .style(line(tokens))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use iced::Background;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The divider is painted in the `line-soft` token, 1px thick.
    #[test]
    fn the_divider_is_a_line_soft_hairline() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let style = line(&t)(&Theme::Dark);
            assert_eq!(
                style.background,
                Some(Background::Color(resolve(&t).line_soft)),
                "{id:?}"
            );
            let h = root_size(horizontal::<()>(&t), iced::Size::new(200.0, 100.0));
            assert_eq!((h.width, h.height), (200.0, 1.0), "{id:?}");
            let v = root_size(vertical::<()>(&t), iced::Size::new(200.0, 100.0));
            assert_eq!((v.width, v.height), (1.0, 100.0), "{id:?}");
        }
    }
}
