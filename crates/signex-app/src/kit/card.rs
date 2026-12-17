//! The mockup `.card`: the panel fill, a 1px border token, the card radius,
//! 12 14 padding. Drawn by the shared card (`signex_widgets::cards`): as
//! wide as its content, handing the body ink to its text.

use iced::widget::container;
use iced::{Element, Padding, Theme};
use signex_types::theme::ThemeTokens;
use signex_widgets::cards::{self, CardOptions, CardTone, CardWidth};

use crate::styles::{DashedOutline, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// Padding inside a card.
pub fn padding() -> Padding {
    cards::card_padding(TS.body)
}

/// Fill, border and radius of a card.
pub fn style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    cards::card_style(tokens, CardTone::Neutral, Some(ti(tokens.text)))
}

/// The frame of a hint, empty or "not connected" card (mockup `.hint`): 1 px
/// dashed `--line-strong`, the card radius.
pub fn dashed_outline(tokens: &ThemeTokens) -> DashedOutline {
    cards::dashed_outline(tokens)
}

/// `content` in a card-padded, full-width hint card with a dashed edge.
pub fn dashed<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    cards::dashed_card(content.into(), tokens, TS.body)
}

/// `content` inside a card.
pub fn card<'a, M: 'a>(tokens: &ThemeTokens, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let options = CardOptions::default()
        .width(CardWidth::Content)
        .text_color(ti(tokens.text));
    cards::card_with(content.into(), options, tokens, TS.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Background;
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
