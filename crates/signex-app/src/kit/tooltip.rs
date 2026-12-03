//! The shared hover hint (#3477, #3480): an opaque card in the theme's paper
//! and border, padded from the spacing scale, kept inside the window and
//! off the control it describes.

use iced::overlay::{Position, Side};
use iced::widget::container;
use iced::{Element, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// `content` with `hint` shown on hover, on the `position` side when it
/// fits there and on the side with the most room otherwise.
pub(crate) fn tooltip<'a, M: 'a>(
    content: Element<'a, M>,
    hint: impl Into<Label<'a>>,
    tokens: &ThemeTokens,
    position: Position,
) -> Element<'a, M> {
    let card = container(text(hint).size(TS.caption).color(ti(tokens.text)))
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(tokens));
    signex_widgets::tooltip(content, card, placement(position))
        .gap(SP.xs)
        .snap_within_viewport(true)
        .boxed()
}

/// A fixed side becomes a preference: the card flips to another side when
/// it does not fit, instead of being pushed back over the control.
pub(crate) fn placement(position: Position) -> Position {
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
