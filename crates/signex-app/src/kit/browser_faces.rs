//! Faces of the Library Browser's side panes (sidebar, rails, toolbar): a
//! pane with a line on one side, a ringed pill, a small-cornered banner
//! ground and a toggle that keeps its outline. Each takes resolved colours.
//! A row that lights is [`super::library_faces::picked_row`], a menu item
//! [`super::library_faces::lit_when`].

use iced::border::Side;
use iced::widget::{button, container};
use iced::{Background, Border, Color, Padding, Theme};

use crate::styles::{HAIRLINE, Radii, Spacing};

const SP: Spacing = Spacing::DEFAULT;

/// Vertical padding of a sidebar entry (a library or a table row).
pub const ENTRY_PAD_Y: f32 = 5.0;

/// Side padding of the dismiss cross on a banner.
pub const DISMISS_PAD_X: f32 = 6.0;

/// The padding of a sidebar entry: the panel step at the sides,
/// [`ENTRY_PAD_Y`] above and below.
pub fn entry_row() -> Padding {
    super::inset::xy(SP.m, ENTRY_PAD_Y)
}

/// A pane of `fill` with a hairline of `line` on its left edge while
/// `line_left`, else on its right edge.
pub fn side_pane(
    fill: Color,
    line: Color,
    line_left: bool,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| {
        let edge = Side::default().width(HAIRLINE);
        let mut border = Border {
            color: line,
            ..Border::default()
        };
        if line_left {
            border.left = edge;
        } else {
            border.right = edge;
        }
        container::Style {
            background: Some(Background::Color(fill)),
            border,
            ..container::Style::default()
        }
    }
}

/// A pill of `fill` inside a hairline ring of `line` (the read-only mark and
/// its badge).
pub fn ringed_pill(fill: Color, line: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: HAIRLINE,
            color: line,
            radius: Radii::GRAPHITE.pill.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `fill` at the small corner, no edge (a list's error banner).
pub fn small_fill(fill: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// An accent-text action with no edge: `hover` behind it under the pointer
/// only (not while pressed), `disabled` ink while it is off, at the small
/// corner.
pub fn hover_link(
    ink: Color,
    disabled: Color,
    hover: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered).then_some(Background::Color(hover)),
        text_color: if status == button::Status::Disabled {
            disabled
        } else {
            ink
        },
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A square toggle in `ink` inside a hairline `edge` at the small corner:
/// `hover` while `on` and under the pointer, bare otherwise.
pub fn edged_toggle(
    on: bool,
    hover: Color,
    ink: Color,
    edge: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: (on || matches!(status, button::Status::Hovered | button::Status::Pressed))
            .then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Color = Color::WHITE;
    const B: Color = Color::BLACK;

    #[test]
    fn an_entry_keeps_its_padding() {
        assert_eq!(entry_row(), Padding::from([5.0, SP.m]));
    }

    #[test]
    fn a_side_pane_draws_its_line_on_one_side() {
        let left = side_pane(A, B, true)(&Theme::Dark);
        let right = side_pane(A, B, false)(&Theme::Dark);
        assert_eq!(left.background, Some(Background::Color(A)));
        assert_eq!(left.border.color, B);
        assert_eq!(left.border.left, Side::default().width(HAIRLINE));
        assert_eq!(left.border.right, Side::default());
        assert_eq!(right.border.right, Side::default().width(HAIRLINE));
        assert_eq!(right.border.left, Side::default());
    }

    /// The pane rule sits on the left side only, on the pane's fill.
    #[test]
    fn a_left_ruled_pane_draws_one_edge() {
        let pane = side_pane(A, B, true)(&Theme::Dark);
        assert_eq!(pane.background, Some(Background::Color(A)));
        assert_eq!(pane.border.color, B);
        assert_eq!(pane.border.left.width, Some(HAIRLINE));
        assert_eq!(pane.border.top.width, None);
        assert_eq!(pane.border.bottom.width, None);
        assert_eq!(pane.border.right.width, None);
    }

    #[test]
    fn a_ringed_pill_is_a_filled_ring() {
        let style = ringed_pill(A, B)(&Theme::Dark);
        assert_eq!(style.background, Some(Background::Color(A)));
        assert_eq!((style.border.width, style.border.color), (HAIRLINE, B));
        assert_eq!(style.border.radius, Radii::GRAPHITE.pill.into());
    }

    #[test]
    fn a_small_fill_has_the_small_corner_and_no_edge() {
        let style = small_fill(A)(&Theme::Dark);
        assert_eq!(style.background, Some(Background::Color(A)));
        assert_eq!(style.border.radius, Radii::GRAPHITE.small.into());
        assert_eq!(style.border.width, 0.0);
    }

    #[test]
    fn a_hover_link_lights_on_hover_only_and_pressed_equals_rest() {
        let look = |status| hover_link(A, B, B)(&Theme::Dark, status);
        let rest = look(button::Status::Active);
        let pressed = look(button::Status::Pressed);
        assert_eq!(rest.background, None);
        assert_eq!(pressed.background, rest.background);
        assert_eq!(pressed.text_color, rest.text_color);
        assert_eq!(
            look(button::Status::Hovered).background,
            Some(Background::Color(B))
        );
        assert_eq!(look(button::Status::Disabled).text_color, B);
        assert_eq!(rest.text_color, A);
        assert_eq!(rest.border.radius, Radii::GRAPHITE.small.into());
    }

    #[test]
    fn an_edged_toggle_lights_while_on_or_hovered_and_keeps_its_edge() {
        let look = |on, status| edged_toggle(on, A, B, B)(&Theme::Dark, status);
        let lit = Some(Background::Color(A));
        assert_eq!(look(true, button::Status::Active).background, lit);
        assert_eq!(look(false, button::Status::Hovered).background, lit);
        assert_eq!(look(false, button::Status::Pressed).background, lit);
        assert_eq!(look(false, button::Status::Active).background, None);
        let style = look(false, button::Status::Active);
        assert_eq!(style.text_color, B);
        assert_eq!((style.border.width, style.border.color), (HAIRLINE, B));
        assert_eq!(style.border.radius, Radii::GRAPHITE.small.into());
    }
}
