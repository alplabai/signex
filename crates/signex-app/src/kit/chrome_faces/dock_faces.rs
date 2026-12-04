//! Faces of the collapsed dock rail and the floating dock card.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Shadow, Theme, border};

use crate::styles::radii::Radii;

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

/// Collapsed rail strip: `bg` fill and a 1 px `line` on `edge`.
pub fn rail(bg: Color, line: Color, edge: Edge) -> impl Fn(&Theme) -> container::Style + 'static {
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
/// the others wash `hover` while hovered or pressed.
pub fn rail_tab(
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

/// Floating panel: one card (card radius, hairline, `shadow`).
pub fn floating_card(
    bg: Color,
    ink: Color,
    line: Color,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The active rail tab carries the accent on its edge; an idle one none.
    #[test]
    fn the_active_rail_tab_carries_the_accent_edge() {
        let on = rail_tab(Color::BLACK, Color::WHITE, Color::BLACK, Edge::Left, true);
        let off = rail_tab(Color::BLACK, Color::WHITE, Color::BLACK, Edge::Left, false);
        let active = on(&Theme::Dark, button::Status::Active);
        assert_eq!(active.border.left.width, RAIL_ACCENT);
        assert_eq!(active.border.left.color, Color::WHITE);
        assert_eq!(off(&Theme::Dark, button::Status::Active).border.left.width, 0.0);
        assert!(off(&Theme::Dark, button::Status::Hovered).background.is_some());
    }

    /// The rail's line sits on the edge it was given and nowhere else.
    #[test]
    fn the_rail_line_is_on_one_edge() {
        let s = rail(Color::BLACK, Color::WHITE, Edge::Top)(&Theme::Dark);
        assert_eq!(s.border.top.width, 1.0);
        assert_eq!(s.border.left.width, 0.0);
        assert_eq!(s.border.right.width, 0.0);
    }
}
