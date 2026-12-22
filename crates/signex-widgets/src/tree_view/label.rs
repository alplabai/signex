//! The label cell of a styled tree row. It takes the room the row's
//! trailing marks leave and its text ends in an ellipsis, so a long name
//! never pushes a pill past the panel edge (mockup rows 27 and 33). A
//! problem row's name is struck through at half its ink (mockup `.missing`).

use iced::widget::{Row, Space, container, space};
use iced::{Background, Color, Element, Length, Theme, Widget};

use super::{ELEM_GAP, TreeMsg};

/// Opacity of the strike line against the problem ink.
pub(super) const STRIKE_ALPHA: f32 = 0.5;
/// Thickness of the strike line.
const STRIKE_WIDTH: f32 = 1.0;

/// `label` filling the room left of the trailing marks; with `strike`, a
/// line of that colour runs through the middle of the text. Without a
/// strike the text itself fills the room, so the row's highlight stays the
/// nearest frame around the name.
pub(super) fn cell(
    label: iced::widget::Text<'static, Theme>,
    strike: Option<Color>,
) -> Element<'static, TreeMsg> {
    match strike {
        Some(ink) => Row::new()
            .push(iced::widget::stack![label.boxed(), strike_line(ink)].boxed())
            .width(Length::Fill)
            .align_y(iced::Alignment::Center)
            .boxed(),
        None => label.width(Length::Fill).boxed(),
    }
}

/// The strike colour of a problem row whose name is drawn in `ink`.
pub(super) fn strike_ink(ink: Color) -> Color {
    Color {
        a: ink.a * STRIKE_ALPHA,
        ..ink
    }
}

/// A line as wide as the text it lies over, centred on its height.
fn strike_line(ink: Color) -> Element<'static, TreeMsg> {
    let line = container(Space::new())
        .width(Length::Fill)
        .height(STRIKE_WIDTH)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(ink)),
            ..container::Style::default()
        });
    container(line)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .boxed()
}

/// What sits between the label and a trailing mark: a fixed gap on a
/// styled row, whose label cell already takes the room, else a spacer that
/// pushes the mark to the right edge.
pub(super) fn spacer(styled: bool) -> Element<'static, TreeMsg> {
    if styled {
        Space::new().width(ELEM_GAP).boxed()
    } else {
        space::horizontal().boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strike_is_the_problem_ink_at_half_opacity() {
        let ink = Color::from_rgb(0.66, 0.19, 0.12);
        let strike = strike_ink(ink);
        assert_eq!((strike.r, strike.g, strike.b), (ink.r, ink.g, ink.b));
        assert!((strike.a - 0.5).abs() < 1e-6, "{strike:?}");
    }
}
