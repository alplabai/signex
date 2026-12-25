//! #3068: extension marks on the board canvas are drawn around their
//! object, follow zoom and pan, and draw nothing once cleared.

use signex_types::pcb::{PcbBoard, Point as BoardPoint, Segment};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::*;
use crate::canvas::Camera;
use crate::canvas_marks::{MarkInk, MarkInput, MarkKind};
use crate::extension::points::{MarkAnchor, MarkTone};
use crate::pcb_canvas::BoardCamera;

fn board(track: Uuid) -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::nil(),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints: Vec::new(),
        segments: vec![Segment {
            locked: false,
            attributes: Default::default(),
            uuid: track,
            start: BoardPoint::new(0.0, 0.0),
            end: BoardPoint::new(10.0, 0.0),
            width: 0.2,
            layer: "TopCopper".into(),
            net: 0,
            unknown_columns: Default::default(),
        }],
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

fn layer(anchor: MarkAnchor) -> MarkLayer {
    MarkLayer {
        inputs: vec![MarkInput {
            anchor,
            kind: MarkKind::Outline,
            tone: MarkTone::Accent,
        }],
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight)),
        pending: None,
    }
}

fn look_at(canvas: &PcbCanvas, x: f32, y: f32, scale: f32) {
    *canvas.camera.borrow_mut() = BoardCamera::from(Camera {
        offset: Point::new(x, y),
        scale,
    });
}

fn outline(placed: &[ScreenMark]) -> Rectangle {
    match placed {
        [ScreenMark::Outline { rect, .. }] => *rect,
        other => panic!("one outline, got {other:?}"),
    }
}

#[test]
fn a_track_mark_is_drawn_around_it_and_follows_zoom_and_pan() {
    let track = Uuid::from_u128(1);
    let board = board(track);
    let canvas = PcbCanvas::new();
    let marks = BoardMarksLayer::new(
        &canvas,
        Some(&board),
        Some(layer(MarkAnchor::Object(track))),
    );

    look_at(&canvas, 0.0, 0.0, 10.0);
    let near = outline(&marks.placed());
    assert!(near.x < 0.0 && near.x + near.width > 100.0, "{near:?}");

    look_at(&canvas, 40.0, 20.0, 20.0);
    let far = outline(&marks.placed());
    let centre = |r: Rectangle| (r.x + r.width / 2.0, r.y + r.height / 2.0);
    let ((nx, ny), (fx, fy)) = (centre(near), centre(far));
    assert!((fx - (nx * 2.0 + 40.0)).abs() < 1e-3, "{far:?}");
    assert!((fy - (ny * 2.0 + 20.0)).abs() < 1e-3, "{far:?}");
}

#[test]
fn no_marks_or_an_unknown_object_draw_nothing() {
    let board = board(Uuid::from_u128(1));
    let canvas = PcbCanvas::new();
    assert!(
        BoardMarksLayer::new(&canvas, Some(&board), None)
            .placed()
            .is_empty()
    );
    let unknown = layer(MarkAnchor::Object(Uuid::from_u128(2)));
    assert!(
        BoardMarksLayer::new(&canvas, Some(&board), Some(unknown))
            .placed()
            .is_empty()
    );
    let at = layer(MarkAnchor::Point {
        x_mm: 1.0,
        y_mm: 2.0,
    });
    assert_eq!(
        BoardMarksLayer::new(&canvas, None, Some(at)).placed().len(),
        1
    );
}
