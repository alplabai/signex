//! How overlay shapes become screen geometry and how their line is drawn:
//! every shape is placed with the canvas's camera, a ghost sits on its
//! object's box moved by the offset, and a dashed overlay is not a solid one.

use iced::{Point, Rectangle};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::*;
use crate::canvas_marks::DASH_PX;
use crate::extension::points::{MarkTone, OverlayStroke};

fn ink() -> MarkInk {
    MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight))
}

fn mm(x_mm: f64, y_mm: f64) -> OverlayPoint {
    OverlayPoint::new(x_mm, y_mm)
}

fn input(shape: OverlayShape, stroke: OverlayStroke) -> OverlayInput {
    OverlayInput {
        overlay: CanvasOverlay::new(shape, stroke, MarkTone::Info),
        label: None,
    }
}

/// Two px per mm, panned by (10, 20).
fn to_screen(x: f64, y: f64) -> Point {
    Point::new(x as f32 * 2.0 + 10.0, y as f32 * 2.0 + 20.0)
}

fn no_object(_: Uuid) -> Option<WorldBox> {
    None
}

fn place_all(inputs: &[OverlayInput]) -> Vec<ScreenOverlay> {
    place(inputs, no_object, to_screen, &ink())
}

#[test]
fn every_shape_is_placed_with_the_cameras_screen_mapping() {
    let inputs = [
        input(
            OverlayShape::Pointer {
                at: mm(1.0, 1.0),
                label: None,
            },
            OverlayStroke::Solid,
        ),
        input(
            OverlayShape::Polyline {
                points: vec![mm(0.0, 0.0), mm(5.0, 0.0)],
                width_mm: 0.5,
            },
            OverlayStroke::Solid,
        ),
        input(
            OverlayShape::Polygon {
                points: vec![mm(0.0, 0.0), mm(4.0, 0.0), mm(4.0, 4.0)],
            },
            OverlayStroke::Solid,
        ),
        input(
            OverlayShape::Rect {
                min: mm(4.0, 6.0),
                max: mm(2.0, 1.0),
            },
            OverlayStroke::Solid,
        ),
    ];
    let placed = place_all(&inputs);
    let shapes: Vec<&ScreenShape> = placed.iter().map(|overlay| &overlay.shape).collect();
    assert!(
        matches!(shapes[0], ScreenShape::Pointer { tip, .. } if *tip == Point::new(12.0, 22.0)),
        "{shapes:?}"
    );
    assert!(
        matches!(shapes[1], ScreenShape::Polyline { points, width_px }
            if points == &[Point::new(10.0, 20.0), Point::new(20.0, 20.0)] && *width_px == 1.5),
        "a half mm line at 2 px per mm is under the hairline and is raised to it: {shapes:?}"
    );
    assert!(
        matches!(shapes[2], ScreenShape::Polygon { points } if points.len() == 3),
        "{shapes:?}"
    );
    assert!(
        matches!(shapes[3], ScreenShape::Rect { rect }
            if *rect == Rectangle::new(Point::new(14.0, 22.0), iced::Size::new(4.0, 10.0))),
        "a box given by its corners in any order: {shapes:?}"
    );
}

#[test]
fn a_shape_that_cannot_be_drawn_is_left_out() {
    let inputs = [
        input(
            OverlayShape::Polyline {
                points: vec![mm(0.0, 0.0)],
                width_mm: 0.2,
            },
            OverlayStroke::Solid,
        ),
        input(
            OverlayShape::Polygon {
                points: vec![mm(0.0, 0.0), mm(1.0, 1.0)],
            },
            OverlayStroke::Solid,
        ),
        input(
            OverlayShape::Rect {
                min: mm(f64::NAN, 0.0),
                max: mm(1.0, 1.0),
            },
            OverlayStroke::Solid,
        ),
        input(
            OverlayShape::ObjectGhost {
                object: Uuid::from_u128(9),
                offset_mm: mm(1.0, 1.0),
            },
            OverlayStroke::Dashed,
        ),
    ];
    assert!(
        place_all(&inputs).is_empty(),
        "a short line, a short outline, a coordinate that is not a number and an unknown object"
    );
}

#[test]
fn an_object_ghost_is_its_box_moved_by_the_offset() {
    let object = Uuid::from_u128(7);
    let held = |id: Uuid| (id == object).then_some([10.0, 10.0, 30.0, 20.0]);
    let ghost = input(
        OverlayShape::ObjectGhost {
            object,
            offset_mm: mm(5.0, -2.0),
        },
        OverlayStroke::Dashed,
    );
    let placed = place(&[ghost], held, to_screen, &ink());
    let [overlay] = placed.as_slice() else {
        panic!("one ghost, got {placed:?}");
    };
    // The box (15..35, 8..18) mm at 2 px per mm and the pan (10, 20).
    assert_eq!(
        overlay.shape,
        ScreenShape::Rect {
            rect: Rectangle::new(Point::new(40.0, 36.0), iced::Size::new(40.0, 20.0)),
        }
    );
    assert!(overlay.dashed);
}

#[test]
fn a_dashed_overlay_is_dashed_and_a_solid_one_is_not() {
    let rect = |stroke| {
        input(
            OverlayShape::Rect {
                min: mm(0.0, 0.0),
                max: mm(1.0, 1.0),
            },
            stroke,
        )
    };
    let placed = place_all(&[rect(OverlayStroke::Solid), rect(OverlayStroke::Dashed)]);
    let dashed: Vec<bool> = placed.iter().map(|overlay| overlay.dashed).collect();
    assert_eq!(dashed, [false, true]);
}

#[test]
fn a_stroke_is_dashed_with_the_marks_dash_and_solid_without() {
    let color = Color::BLACK;
    let solid = stroke(color, 2.0, false);
    let dashed = stroke(color, 2.0, true);
    assert!(
        solid.line_dash.segments.is_empty(),
        "a solid line has no dash"
    );
    assert_eq!(dashed.line_dash.segments, &DASH_PX[..]);
    assert_eq!((solid.width, dashed.width), (2.0, 2.0));
}

#[test]
fn a_pointers_label_is_rendered_in_the_given_language() {
    let labelled = CanvasOverlay::new(
        OverlayShape::Pointer {
            at: mm(0.0, 0.0),
            label: Some(signex_i18n_ids::Translatable::legacy_english("Here")),
        },
        OverlayStroke::Solid,
        MarkTone::Accent,
    );
    let layer = OverlayLayer::of(
        [&labelled],
        &I18n::en_us(),
        &theme_tokens(ThemeId::GraphiteLight),
    )
    .expect("one overlay");
    assert_eq!(layer.inputs[0].label.as_deref(), Some("Here"));
    let none = OverlayLayer::of(
        std::iter::empty::<&CanvasOverlay>(),
        &I18n::en_us(),
        &theme_tokens(ThemeId::GraphiteLight),
    );
    assert_eq!(none, None, "no overlay, no layer");
}
