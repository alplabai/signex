//! Faces of the dialog body parts: a callout's ground and a list's head row.

use iced::widget::container;
use iced::{Background, Border, Color, Theme};

use crate::styles::radii::Radii;

/// A callout's ground: the soft tone `fill` at the control radius, its text
/// in `ink`.
pub fn callout_ground(fill: Color, ink: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The head row of a dialog list: `fill` and `ink`, the two top corners
/// rounded to `radius` (it sits inside the list's own border).
pub fn head_row_ground(
    fill: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            radius: iced::border::Radius::default()
                .top_left(radius)
                .top_right(radius),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A thumbnail tile: `ground` (none paints nothing) with a 1 px `edge` when
/// there is one and no edge when there is none, at `radius`.
pub fn tile_ground(
    ground: Option<Color>,
    edge: Option<Color>,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: ground.map(Background::Color),
        border: Border {
            width: if edge.is_some() { 1.0 } else { 0.0 },
            color: edge.unwrap_or(Color::TRANSPARENT),
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A list row's ground: `fill` (none paints nothing) with per-corner
/// `radius`, so the last row can follow its list's rounded bottom.
pub fn row_ground(
    fill: Option<Color>,
    radius: iced::border::Radius,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border {
            radius,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile draws an edge only when it is given one.
    #[test]
    fn a_tile_draws_an_edge_only_when_given_one() {
        let with = tile_ground(None, Some(Color::WHITE), 3.0)(&Theme::Dark);
        assert_eq!(with.border.width, 1.0);
        assert_eq!(with.border.color, Color::WHITE);
        let without = tile_ground(Some(Color::BLACK), None, 3.0)(&Theme::Dark);
        assert_eq!(without.border.width, 0.0);
        assert_eq!(without.background, Some(Background::Color(Color::BLACK)));
    }

    /// A row ground carries its fill and its corner radius.
    #[test]
    fn a_row_ground_carries_fill_and_radius() {
        let radius = iced::border::Radius::default().bottom_left(4.0);
        let s = row_ground(Some(Color::WHITE), radius)(&Theme::Dark);
        assert_eq!(s.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(s.border.radius, radius);
        assert_eq!(row_ground(None, radius)(&Theme::Dark).background, None);
    }

    /// A callout rounds all four corners alike; a head row only the top two.
    #[test]
    fn a_head_row_rounds_only_its_top_corners() {
        let callout = callout_ground(Color::BLACK, Color::WHITE)(&Theme::Dark);
        assert_eq!(callout.border.radius.bottom_left, Radii::GRAPHITE.control);
        let head = head_row_ground(Color::BLACK, Color::WHITE, 5.0)(&Theme::Dark);
        assert_eq!(head.border.radius.top_left, 5.0);
        assert_eq!(head.border.radius.bottom_left, 0.0);
    }
}
