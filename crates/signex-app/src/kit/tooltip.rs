//! The shared hover hint (#3477, #3480): an opaque card in the theme's paper
//! and border, padded from the spacing scale, kept inside the window and
//! off the control it describes. A see-through tooltip is unreadable over
//! the rows it floats on.

use iced::overlay::{Position, Side};
use iced::widget::container;
use iced::{Element, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::metrics::{TOOLTIP_GAP, TOOLTIP_PAD_X, TOOLTIP_PAD_Y};
use crate::styles::{TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// The opaque fill, border and shadow of a tooltip: the context-menu card.
pub fn style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    crate::styles::context_menu(tokens)
}

/// Padding inside a tooltip.
pub fn padding() -> Padding {
    Padding::from([TOOLTIP_PAD_Y, TOOLTIP_PAD_X])
}

/// `content` with `hint` shown on hover, on the `position` side when it
/// fits there and on the side with the most room otherwise.
pub fn tooltip<'a, M: 'a>(
    content: Element<'a, M>,
    hint: impl Into<Label<'a>>,
    tokens: &ThemeTokens,
    position: Position,
) -> Element<'a, M> {
    let card = container(text(hint).size(TS.caption).color(ti(tokens.text)))
        .padding(padding())
        .style(style(tokens));
    signex_widgets::tooltip(content, card, placement(position))
        .gap(TOOLTIP_GAP)
        .snap_within_viewport(true)
        .boxed()
}

/// A fixed side becomes a preference: the card flips to another side when
/// it does not fit, instead of being pushed back over the control.
pub fn placement(position: Position) -> Position {
    let preference = match position {
        Position::Top => Side::Top,
        Position::Bottom => Side::Bottom,
        Position::Left => Side::Left,
        Position::Right => Side::Right,
        other => return other,
    };
    Position::Auto { preference }
}

#[cfg(test)]
#[path = "tooltip_tests.rs"]
mod tests;
