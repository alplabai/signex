//! One-sided hairline edges and a framed ground that keeps its ink: the
//! rule along a pane's side, a header band's foot and a code box.

use iced::widget::container;
use iced::{Background, Border, Color, Theme, border};

use crate::styles::HAIRLINE;

/// A hairline of `color` on one side.
fn side(color: Color) -> border::Side {
    border::Side::default().color(color).width(HAIRLINE)
}

/// A hairline of `color` along the bottom of a row's face.
pub fn bottom_border(color: Color) -> Border {
    Border {
        bottom: side(color),
        ..Border::default()
    }
}

/// A container with a hairline of `color` on its left side only.
pub fn left(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border {
            left: side(color),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A container with a hairline of `color` on its top side only.
pub fn top(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border {
            top: side(color),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A container with a hairline of `color` on its bottom side only.
pub fn bottom(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: bottom_border(color),
        ..container::Style::default()
    }
}

/// A band of `fill` with a hairline of `color` along its foot.
pub fn bottom_on(fill: Color, color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: bottom_border(color),
        ..container::Style::default()
    }
}

/// `fill` inside a hairline `edge` at `radius`, with `ink` as the text
/// colour of what it holds.
pub fn framed_ink(
    fill: Color,
    ink: Color,
    edge: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            color: edge,
            width: HAIRLINE,
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each edge draws its one side and nothing else.
    #[test]
    fn an_edge_draws_one_side_only() {
        let c = Color::WHITE;
        let at = |style: container::Style| {
            let b = style.border;
            [b.top.width, b.right.width, b.bottom.width, b.left.width].map(|w| w.is_some())
        };
        assert_eq!(at(left(c)(&Theme::Dark)), [false, false, false, true]);
        assert_eq!(at(top(c)(&Theme::Dark)), [true, false, false, false]);
        assert_eq!(at(bottom(c)(&Theme::Dark)), [false, false, true, false]);
        let band = bottom_on(Color::BLACK, c)(&Theme::Dark);
        assert_eq!(band.background, Some(Background::Color(Color::BLACK)));
        assert_eq!(at(band), [false, false, true, false]);
    }

    /// A bottom rule is a hairline of its colour on the bottom side, with
    /// no all-round edge.
    #[test]
    fn a_bottom_rule_is_a_hairline_of_its_colour() {
        let rule = bottom(Color::BLACK)(&Theme::Dark);
        assert_eq!(rule.border.width, 0.0);
        assert_eq!(rule.border.bottom.width, Some(HAIRLINE));
        assert_eq!(rule.border.bottom.color, Some(Color::BLACK));
        assert_eq!(rule.border.top.width, None);
        assert_eq!(rule.background, None);
    }

    /// A top or left rule (a picker's foot, a preview's side) is a hairline
    /// of its colour on that side alone.
    #[test]
    fn the_top_and_left_rules_are_hairlines_of_their_colour() {
        let c = Color::BLACK;
        assert_eq!(top(c)(&Theme::Dark).border, Border::default().top(side(c)));
        assert_eq!(
            left(c)(&Theme::Dark).border,
            Border::default().left(side(c))
        );
    }

    /// A framed ground has its fill, its ink and a hairline all round.
    #[test]
    fn a_framed_ground_keeps_its_ink() {
        let s = framed_ink(Color::BLACK, Color::WHITE, Color::WHITE, 4.0)(&Theme::Dark);
        assert_eq!(s.text_color, Some(Color::WHITE));
        assert_eq!(s.border.width, HAIRLINE);
        // A key cap (Preferences) is a framed ground: its line colour holds.
        let cap = framed_ink(Color::WHITE, Color::BLACK, Color::BLACK, 3.0)(&Theme::Dark);
        assert_eq!((cap.border.color, cap.border.width), (Color::BLACK, 1.0));
    }
}
