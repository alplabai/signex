//! Faces of the History panel's commit and message cards: a hairline card
//! over the panel ground and the quiet outlined button on a card.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Padding, Theme};

use super::inset::xy;
use crate::styles::Spacing;

/// Gap between the History panel's cards, and the card's inset above and
/// below its content.
pub const HISTORY_CARD_GAP: f32 = 6.0;

/// Side inset of a button on a History card.
const HISTORY_BUTTON_PAD_X: f32 = 6.0;

/// Padding of a History card: [`HISTORY_CARD_GAP`] above and below, the
/// medium step at the sides.
pub fn history_card_pad() -> Padding {
    xy(Spacing::DEFAULT.m, HISTORY_CARD_GAP)
}

/// Padding of the restore and cancel buttons on a History card.
pub fn history_button_pad() -> Padding {
    xy(HISTORY_BUTTON_PAD_X, Spacing::DEFAULT.xs)
}

/// A History card's ground: `bg` (`None`: nothing) inside a hairline of
/// `edge`, its content in `ink`.
pub fn outlined_card(
    bg: Option<Background>,
    ink: Color,
    edge: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: bg,
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            radius: 3.0.into(),
            color: edge,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A button with no fill, a hairline of `edge` and its label in `ink`,
/// the same in every state.
pub fn quiet_outline_button(
    ink: Color,
    edge: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _| button::Style {
        background: None,
        border: Border {
            width: 1.0,
            radius: 2.0.into(),
            color: edge,
            ..Border::default()
        },
        text_color: ink,
        ..button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_pad_is_six_above_and_the_medium_step_at_the_sides() {
        let p = history_card_pad();
        assert_eq!((p.top, p.bottom), (6.0, 6.0));
        assert_eq!((p.left, p.right), (Spacing::DEFAULT.m, Spacing::DEFAULT.m));
    }

    #[test]
    fn button_pad_is_the_small_step_above_and_six_at_the_sides() {
        let p = history_button_pad();
        assert_eq!(
            (p.top, p.bottom),
            (Spacing::DEFAULT.xs, Spacing::DEFAULT.xs)
        );
        assert_eq!((p.left, p.right), (6.0, 6.0));
    }

    #[test]
    fn card_and_button_keep_their_edge_and_ink() {
        let (ink, edge) = (Color::WHITE, Color::BLACK);
        let card = outlined_card(None, ink, edge)(&Theme::Dark);
        assert_eq!(card.text_color, Some(ink));
        assert_eq!(card.border.color, edge);
        let face = quiet_outline_button(ink, edge)(&Theme::Dark, button::Status::Active);
        assert_eq!(face.text_color, ink);
        assert_eq!(face.border.color, edge);
        assert!(face.background.is_none());
    }
}
