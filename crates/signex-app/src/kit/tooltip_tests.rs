//! #3477: the hint card is opaque in both Graphite themes, and a hint near
//! a panel's right or bottom edge stays in the window without covering its
//! control.

use iced::overlay::{Position, Side};
use iced::{Background, Point, Rectangle, Size, Theme};
use signex_types::theme::{ThemeId, theme_tokens};

use super::placement;

const WINDOW: Rectangle = Rectangle::new(Point::ORIGIN, Size::new(1280.0, 800.0));
const CARD: Size = Size::new(180.0, 24.0);
const GAP: f32 = 4.0;

fn shown(control: Rectangle, asked: Position) -> Rectangle {
    placement(asked).resolve(control, CARD, GAP, Point::ORIGIN, WINDOW, true)
}

fn inside(card: Rectangle) -> bool {
    card.x >= WINDOW.x
        && card.y >= WINDOW.y
        && card.x + card.width <= WINDOW.x + WINDOW.width
        && card.y + card.height <= WINDOW.y + WINDOW.height
}

#[test]
fn the_card_is_opaque_with_a_border_in_both_graphite_themes() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let style = crate::styles::context_menu(&tokens)(&Theme::Light);
        let Some(Background::Color(fill)) = style.background else {
            panic!("{id:?}: no flat background");
        };
        assert_eq!(fill.a, 1.0, "{id:?}: the hint shows what is under it");
        assert!(style.border.width > 0.0, "{id:?}: no border");
        assert!(style.border.color.a > 0.0, "{id:?}: an invisible border");
    }
}

/// The kit's tooltip style is that card: the paper fill, the border token
/// and the shadow token, on both themes, padded from the spacing scale.
#[test]
fn the_tooltip_is_opaque_with_a_shadow() {
    use crate::styles::{Spacing, ti};
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let t = theme_tokens(id);
        let s = super::style(&t)(&Theme::Dark);
        let Some(Background::Color(fill)) = s.background else {
            panic!("{id:?}: no fill");
        };
        assert_eq!(fill, ti(t.paper), "{id:?}");
        assert_eq!(fill.a, 1.0, "{id:?}: the fill is opaque");
        assert_eq!(s.border.color, ti(t.border), "{id:?}");
        assert!(s.shadow.blur_radius > 0.0, "{id:?}");
    }
    let sp = Spacing::DEFAULT;
    assert_eq!(super::padding(), iced::Padding::from([sp.xs, sp.s]));
}

/// The ⋯ button at the right edge of a docked panel: the hint stays below
/// it, inside the window, and leaves the button uncovered.
#[test]
fn a_hint_near_the_right_edge_stays_in_the_window_off_its_control() {
    let control = Rectangle::new(Point::new(1262.0, 300.0), Size::new(16.0, 18.0));
    let card = shown(control, Position::Bottom);
    assert!(inside(card), "{card:?}");
    assert!(!card.intersects(&control), "{card:?} covers {control:?}");
    assert!(card.y >= control.y + control.height, "below: {card:?}");
}

/// A control on the window's last row: no room below, so the hint flips
/// above instead of being pushed back over it.
#[test]
fn a_hint_with_no_room_below_flips_above() {
    let control = Rectangle::new(Point::new(600.0, 776.0), Size::new(80.0, 20.0));
    let card = shown(control, Position::Bottom);
    assert!(inside(card), "{card:?}");
    assert!(!card.intersects(&control), "{card:?} covers {control:?}");
    assert!(card.y + card.height <= control.y, "above: {card:?}");
}

/// A button at the window's left edge (Edit board shape… in a left dock):
/// the hint's left edge is clamped into the window.
#[test]
fn a_hint_at_the_left_edge_is_not_cut_off() {
    let control = Rectangle::new(Point::new(2.0, 200.0), Size::new(90.0, 22.0));
    let card = shown(control, Position::Bottom);
    assert!(inside(card), "{card:?}");
    assert!(!card.intersects(&control));
}

#[test]
fn a_fixed_side_becomes_a_preference() {
    assert_eq!(
        placement(Position::Top),
        Position::Auto {
            preference: Side::Top
        }
    );
    assert_eq!(placement(Position::FollowCursor), Position::FollowCursor);
}
