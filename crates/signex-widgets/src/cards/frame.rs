//! The card frame and its options: how wide a card is, the ink its text
//! takes, and the dashed hint card. The app kit's `kit::card` is built from
//! these, so there is one card.

use iced::widget::container;
use iced::{Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use super::{CardMetrics, CardStyle, CardTone};
use crate::dashed_frame::{DashedOutline, dashed_frame};
use crate::theme_ext::{self, HAIRLINE, Radii};

/// How wide a card is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardWidth {
    /// Across the width it is given (the cards of a panel).
    #[default]
    Fill,
    /// As wide as its content (the app kit's `kit::card`).
    Content,
}

/// What a card looks like past its content: its tone, its width and the
/// ink its text takes. The default is the neutral, full-width card that
/// leaves the text ink to its content.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CardOptions {
    pub tone: CardTone,
    pub width: CardWidth,
    /// The text colour the card hands to its content; `None` leaves it to
    /// the content.
    pub text_color: Option<Color>,
}

impl CardOptions {
    /// A card in `tone`.
    pub fn tone(self, tone: CardTone) -> Self {
        Self { tone, ..self }
    }

    /// A card laid out `width` wide.
    pub fn width(self, width: CardWidth) -> Self {
        Self { width, ..self }
    }

    /// A card that hands `ink` to its text.
    pub fn text_color(self, ink: Color) -> Self {
        Self {
            text_color: Some(ink),
            ..self
        }
    }
}

/// Padding inside a card at the body text size `body` (12 14 at 12 px).
pub fn card_padding(body: f32) -> Padding {
    CardMetrics::from_text_size(body).card_padding()
}

/// Fill, hairline edge and radius of a card in `tone`, and the text colour
/// it hands to its content.
pub fn card_style(
    tokens: &ThemeTokens,
    tone: CardTone,
    text_color: Option<Color>,
) -> impl Fn(&Theme) -> container::Style + 'static {
    let (fill, edge) = CardStyle::from_tokens(tokens).surface(tone);
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color,
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `content` in a card set by `options`, sized from `body`, the body text
/// size.
pub fn card_with<'a, M: 'a>(
    content: Element<'a, M>,
    options: CardOptions,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let frame = container(content)
        .padding(card_padding(body))
        .style(card_style(tokens, options.tone, options.text_color));
    match options.width {
        CardWidth::Fill => frame.width(Length::Fill).boxed(),
        CardWidth::Content => frame.boxed(),
    }
}

/// The frame of a hint, empty or "not connected" card (mockup `.hint`): 1 px
/// dashed `--line-strong`, the card radius, 3 px dashes 3 px apart.
pub fn dashed_outline(tokens: &ThemeTokens) -> DashedOutline {
    let line_strong = tokens
        .extended
        .line_strong
        .map_or(theme_ext::border_color(tokens), |c| theme_ext::to_color(&c));
    DashedOutline {
        color: line_strong,
        width: HAIRLINE,
        radius: Radii::GRAPHITE.card,
        dash: [3.0, 3.0],
    }
}

/// `content` in a card-padded, full-width hint card with a dashed edge and
/// no fill, sized from `body`, the body text size.
pub fn dashed_card<'a, M: 'a>(
    content: Element<'a, M>,
    tokens: &ThemeTokens,
    body: f32,
) -> Element<'a, M> {
    let inner = container(content)
        .padding(card_padding(body))
        .width(Length::Fill);
    dashed_frame(inner.boxed(), dashed_outline(tokens))
}
