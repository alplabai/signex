//! The row faces: their fills, inks and corners, and the kit's other row
//! looks being these faces.

use super::*;
use crate::styles::radii::Radii;
use crate::styles::tokens::{Overlay, overlay};
use iced::Border;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::button;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const STATUSES: [button::Status; 4] = [
    button::Status::Active,
    button::Status::Hovered,
    button::Status::Pressed,
    button::Status::Disabled,
];

fn style(t: &ThemeTokens, face: RowFace, selected: bool, s: button::Status) -> button::Style {
    face_style(t, face, selected)(&Theme::Dark, s)
}

fn bg(c: iced::Color) -> Option<Background> {
    Some(Background::Color(c))
}

/// The kit face: `selected` fill and ink, the hover overlay while hovered
/// or pressed, the small corner.
#[test]
fn the_kit_face_is_the_kit_row() {
    for id in THEMES {
        let t = theme_tokens(id);
        let r = resolve(&t);
        let on = style(&t, RowFace::Kit, true, button::Status::Hovered);
        assert_eq!(on.background, bg(r.selected), "{id:?}");
        assert_eq!(on.text_color, r.selected_ink, "{id:?}");
        assert_eq!(on.border.radius, Radii::GRAPHITE.small.into(), "{id:?}");
        let hover = overlay(&t, Overlay::Hover);
        for s in [button::Status::Hovered, button::Status::Pressed] {
            assert_eq!(style(&t, RowFace::Kit, false, s).background, bg(hover));
        }
        let rest = style(&t, RowFace::Kit, false, button::Status::Active);
        assert_eq!(rest.background, None, "{id:?}");
        assert_eq!(rest.text_color, ti(t.text), "{id:?}");
    }
}

/// The overlay face is the kit face with the corner it is given; the kit
/// face is the overlay face at the small corner.
#[test]
fn the_overlay_face_is_the_kit_face_with_its_own_corner() {
    for id in THEMES {
        let t = theme_tokens(id);
        let square = RowFace::Overlay { radius: 0.0 };
        let hover = overlay(&t, Overlay::Hover);
        for selected in [false, true] {
            for s in STATUSES {
                let kit = style(&t, RowFace::Kit, selected, s);
                let small = RowFace::Overlay {
                    radius: Radii::GRAPHITE.small,
                };
                assert_eq!(kit, style(&t, small, selected, s), "{id:?} {s:?}");
                let sq = style(&t, square, selected, s);
                assert_eq!(sq.border.radius, 0.0_f32.into(), "{id:?} {s:?}");
                assert_eq!(sq.background, kit.background, "{id:?} {s:?}");
                assert_eq!(sq.text_color, kit.text_color, "{id:?} {s:?}");
            }
        }
        let pressed = style(&t, square, false, button::Status::Pressed);
        assert_eq!(pressed.background, bg(hover), "{id:?}");
        let on = style(&t, square, true, button::Status::Active);
        assert_eq!(on.text_color, resolve(&t).selected_ink, "{id:?}");
    }
}

/// The plain face: `selected` fill with the text ink, the `hover` token
/// only while hovered, the corner it is given.
#[test]
fn the_plain_face_hovers_with_the_hover_token() {
    for id in THEMES {
        let t = theme_tokens(id);
        let r = resolve(&t);
        let face = RowFace::Plain { radius: 3.0 };
        let on = style(&t, face, true, button::Status::Active);
        assert_eq!(on.background, bg(r.selected), "{id:?}");
        assert_eq!(on.text_color, ti(t.text), "{id:?}");
        assert_eq!(on.border.radius, 3.0_f32.into(), "{id:?}");
        let hot = style(&t, face, false, button::Status::Hovered);
        assert_eq!(hot.background, bg(ti(t.hover)), "{id:?}");
        let pressed = style(&t, face, false, button::Status::Pressed);
        assert_eq!(pressed.background, None, "{id:?}");
    }
}

/// The menu-item face is the plain face with the small corner.
#[test]
fn the_menu_item_face_is_plain_with_the_small_corner() {
    for id in THEMES {
        let t = theme_tokens(id);
        let small = RowFace::Plain {
            radius: Radii::GRAPHITE.small,
        };
        for selected in [false, true] {
            for s in STATUSES {
                assert_eq!(
                    style(&t, RowFace::MenuItem, selected, s),
                    style(&t, small, selected, s),
                    "{id:?} {s:?}"
                );
            }
        }
    }
}

/// The edge face is square, never changes the ink, and hovers only when
/// asked to.
#[test]
fn the_edge_face_is_square_and_hovers_when_asked() {
    for id in THEMES {
        let t = theme_tokens(id);
        let r = resolve(&t);
        let face = |hover| RowFace::Edge {
            width: 2.0,
            hover,
            keep_room: true,
        };
        let on = style(&t, face(false), true, button::Status::Hovered);
        assert_eq!(on.background, bg(r.selected), "{id:?}");
        assert_eq!(on.text_color, ti(t.text), "{id:?}");
        assert_eq!(on.border, Border::default(), "{id:?}");
        let quiet = style(&t, face(false), false, button::Status::Hovered);
        assert_eq!(quiet.background, None, "{id:?}");
        let hot = style(&t, face(true), false, button::Status::Hovered);
        assert_eq!(hot.background, bg(ti(t.hover)), "{id:?}");
    }
}

/// `row_button::style` is the square plain face and `button::list_row` is
/// the menu-item face, in every state.
#[test]
fn the_old_row_looks_are_table_faces() {
    for id in THEMES {
        let t = theme_tokens(id);
        let square = RowFace::Plain { radius: 0.0 };
        for selected in [false, true] {
            for s in STATUSES {
                let row = crate::kit::row_button::style(&t, selected)(&Theme::Dark, s);
                assert_eq!(row, style(&t, square, selected, s), "{id:?} {s:?}");
                let list = crate::kit::button::list_row(&t, selected)(&Theme::Dark, s);
                assert_eq!(
                    list,
                    style(&t, RowFace::MenuItem, selected, s),
                    "{id:?} {s:?}"
                );
            }
        }
    }
}
