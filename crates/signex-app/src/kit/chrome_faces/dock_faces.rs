//! Faces of the collapsed dock rail. The floating dock card is
//! [`crate::kit::bar_faces::popover`] at the card radius.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme, border};

/// Width of the accent line on the inner edge of the active rail tab.
const RAIL_ACCENT: f32 = 2.0;

/// The edge of a box a line is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
}

fn side(color: Color, width: f32) -> border::Side {
    border::Side::default().color(color).width(width)
}

fn on_edge(border: &mut Border, edge: Edge, line: border::Side) {
    match edge {
        Edge::Left => border.left = line,
        Edge::Right => border.right = line,
        Edge::Top => border.top = line,
    }
}

/// `bg` with a 1 px `line` on one `edge` only: the collapsed dock rail, the
/// start screen's navigation column.
pub fn ruled_fill(
    bg: Color,
    line: Color,
    edge: Edge,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| {
        let mut border = Border::default();
        on_edge(&mut border, edge, side(line, 1.0));
        container::Style {
            background: Some(Background::Color(bg)),
            border,
            ..container::Style::default()
        }
    }
}

/// Rail tab: the active one is `soft` and shows a 2 px `accent` on `edge`;
/// the others wash `hover` while hovered or pressed. No border otherwise
/// (unlike [`super::strips::framed_rail_tab`]).
pub fn accent_rail_tab(
    hover: Color,
    accent: Color,
    soft: Color,
    edge: Edge,
    is_active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if is_active {
            Some(Background::Color(soft))
        } else if hovered {
            Some(Background::Color(hover))
        } else {
            None
        };
        let mut border = Border::default();
        if is_active {
            on_edge(&mut border, edge, side(accent, RAIL_ACCENT));
        }
        button::Style {
            background,
            border,
            ..button::Style::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The active rail tab carries the accent on its edge; an idle one none.
    #[test]
    fn the_active_rail_tab_carries_the_accent_edge() {
        let on = accent_rail_tab(Color::BLACK, Color::WHITE, Color::BLACK, Edge::Left, true);
        let off = accent_rail_tab(Color::BLACK, Color::WHITE, Color::BLACK, Edge::Left, false);
        let active = on(&Theme::Dark, button::Status::Active);
        assert_eq!(active.border.left.width, Some(RAIL_ACCENT));
        assert_eq!(active.border.left.color, Some(Color::WHITE));
        // An inactive tab sets no side at all (`None`: no edge).
        assert_eq!(
            off(&Theme::Dark, button::Status::Active).border.left.width,
            None
        );
        assert!(
            off(&Theme::Dark, button::Status::Hovered)
                .background
                .is_some()
        );
    }

    /// The rail's line sits on the edge it was given and nowhere else.
    #[test]
    fn the_rail_line_is_on_one_edge() {
        let s = ruled_fill(Color::BLACK, Color::WHITE, Edge::Top)(&Theme::Dark);
        // A side the face does not set has no width of its own (`None`).
        assert_eq!(s.border.top.width, Some(1.0));
        assert_eq!(s.border.left.width, None);
        assert_eq!(s.border.right.width, None);
    }

    /// Every edge draws the line, in its colour and 1 px, on that side only:
    /// the start screen's navigation column rules its Right edge.
    #[test]
    fn each_edge_rules_its_own_side_only() {
        let line = side(Color::WHITE, 1.0);
        let none = border::Side::default();
        for edge in [Edge::Left, Edge::Right, Edge::Top] {
            let s = ruled_fill(Color::BLACK, Color::WHITE, edge)(&Theme::Dark);
            let b = s.border;
            assert_eq!(s.background, Some(Background::Color(Color::BLACK)));
            assert_eq!(b.width, 0.0);
            assert_eq!(b.bottom, none);
            let expect = |e: Edge| if e == edge { line } else { none };
            assert_eq!(b.left, expect(Edge::Left), "{edge:?}: left");
            assert_eq!(b.right, expect(Edge::Right), "{edge:?}: right");
            assert_eq!(b.top, expect(Edge::Top), "{edge:?}: top");
        }
        let right = ruled_fill(Color::BLACK, Color::WHITE, Edge::Right)(&Theme::Dark);
        assert_eq!(right.border.right.color, Some(Color::WHITE));
        assert_eq!(right.border.right.width, Some(1.0));
    }
}
