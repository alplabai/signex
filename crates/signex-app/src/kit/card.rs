//! The mockup `.card`: the panel fill, a 1px border token, the card radius,
//! 12 14 padding.

use iced::widget::container;
use iced::{Background, Border, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

use super::metrics::{CARD_BORDER, CARD_PAD_X, CARD_PAD_Y};
use crate::styles::radii::Radii;
use crate::styles::tokens::resolve;
use crate::styles::{DashedOutline, HAIRLINE, dashed_frame, ti};

/// Padding inside a card.
pub fn padding() -> Padding {
    Padding::from([CARD_PAD_Y, CARD_PAD_X])
}

/// Fill, border and radius of a card.
pub fn style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let (bg, ink, line) = (ti(tokens.panel_bg), ti(tokens.text), ti(tokens.border));
    move |_: &Theme| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(ink),
        border: Border {
            width: CARD_BORDER,
            color: line,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The frame of a hint, empty or "not connected" card (mockup `.hint`): 1 px
/// dashed `--line-strong`, the card radius.
pub fn dashed_outline(tokens: &ThemeTokens) -> DashedOutline {
    DashedOutline {
        color: resolve(tokens).line_strong,
        width: HAIRLINE,
        radius: Radii::GRAPHITE.card,
        dash: [3.0, 3.0],
    }
}

/// `content` in a card-padded, full-width hint card with a dashed edge.
pub fn dashed<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let inner = container(content.into())
        .padding(padding())
        .width(Length::Fill);
    dashed_frame(inner.boxed(), dashed_outline(tokens))
}

/// `content` inside a card.
pub fn card<'a, M: 'a>(tokens: &ThemeTokens, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content.into())
        .padding(padding())
        .style(style(tokens))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The card is the panel fill with a border-token edge at the card
    /// radius, and pads 12 14.
    #[test]
    fn the_card_follows_the_mockup() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let s = style(&t)(&Theme::Dark);
            assert_eq!(
                s.background,
                Some(Background::Color(ti(t.panel_bg))),
                "{id:?}"
            );
            assert_eq!(s.border.color, ti(t.border), "{id:?}");
            assert_eq!(s.border.width, 1.0, "{id:?}");
            assert_eq!(s.border.radius, 10.0.into(), "{id:?}");
        }
        assert_eq!(padding(), Padding::from([12.0, 14.0]));
    }
}
