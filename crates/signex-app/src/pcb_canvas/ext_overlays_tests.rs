//! Extension overlays on the board canvas reach its drawn geometry: placed
//! with the live camera, a track's ghost on the track, and nothing drawn
//! without an overlay or for an object the board does not hold.

use signex_types::pcb::{PcbBoard, Point as BoardPoint, Segment};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::*;
use crate::canvas::Camera;
use crate::canvas_marks::MarkInk;
use crate::canvas_overlays::{OverlayInput, ScreenShape};
use crate::extension::points::{
    CanvasOverlay, MarkTone, OverlayPoint, OverlayShape, OverlayStroke,
};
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

fn layer(shapes: Vec<OverlayShape>, stroke: OverlayStroke) -> OverlayLayer {
    OverlayLayer {
        inputs: shapes
            .into_iter()
            .map(|shape| OverlayInput {
                overlay: CanvasOverlay::new(shape, stroke, MarkTone::Accent),
                label: None,
            })
            .collect(),
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight)),
    }
}

fn look_at(canvas: &PcbCanvas, x: f32, y: f32, scale: f32) {
    *canvas.camera.borrow_mut() = BoardCamera::from(Camera {
        offset: Point::new(x, y),
        scale,
    });
}

fn ghost(object: Uuid) -> OverlayShape {
    OverlayShape::ObjectGhost {
        object,
        offset_mm: OverlayPoint::new(5.0, 3.0),
    }
}

#[test]
fn an_overlays_shapes_reach_the_board_canvas_geometry() {
    let track = Uuid::from_u128(1);
    let board = board(track);
    let canvas = PcbCanvas::new();
    let shapes = vec![
        OverlayShape::Polyline {
            points: vec![OverlayPoint::new(0.0, 0.0), OverlayPoint::new(2.0, 1.0)],
            width_mm: 0.3,
        },
        ghost(track),
        ghost(Uuid::from_u128(2)),
    ];
    let overlays = BoardOverlaysLayer::new(
        &canvas,
        Some(&board),
        Some(layer(shapes, OverlayStroke::Dashed)),
    );

    look_at(&canvas, 0.0, 0.0, 10.0);
    let near = overlays.placed();
    let [line, moved] = near.as_slice() else {
        panic!("the line and the ghost of the held track, got {near:?}");
    };
    assert!(
        matches!(&line.shape, ScreenShape::Polyline { points, width_px }
            if points == &[Point::new(0.0, 0.0), Point::new(20.0, 10.0)] && (*width_px - 3.0).abs() < 1e-3),
        "{line:?}"
    );
    let ScreenShape::Rect { rect } = &moved.shape else {
        panic!("a ghost is a box, got {moved:?}");
    };
    // The track runs 0..10 mm at y = 0: its ghost is 5 mm right, 3 down.
    assert!(rect.x > 40.0 && rect.x < 52.0, "{rect:?}");
    assert!(rect.y > 22.0 && rect.y < 32.0, "{rect:?}");
    assert!(rect.width > 99.0 && rect.width < 110.0, "{rect:?}");
    assert!(line.dashed && moved.dashed);

    look_at(&canvas, 40.0, 20.0, 20.0);
    let far = overlays.placed();
    assert!(
        matches!(&far[0].shape, ScreenShape::Polyline { points, .. }
            if points[1] == Point::new(80.0, 40.0)),
        "zoom and pan move the line: {far:?}"
    );
}

#[test]
fn no_overlay_or_an_unknown_object_draws_nothing() {
    let board = board(Uuid::from_u128(1));
    let canvas = PcbCanvas::new();
    assert!(
        BoardOverlaysLayer::new(&canvas, Some(&board), None)
            .placed()
            .is_empty()
    );
    let unknown = layer(vec![ghost(Uuid::from_u128(2))], OverlayStroke::Solid);
    assert!(
        BoardOverlaysLayer::new(&canvas, Some(&board), Some(unknown))
            .placed()
            .is_empty()
    );
    let pointer = layer(
        vec![OverlayShape::Pointer {
            at: OverlayPoint::new(1.0, 2.0),
            label: None,
        }],
        OverlayStroke::Solid,
    );
    assert_eq!(
        BoardOverlaysLayer::new(&canvas, None, Some(pointer))
            .placed()
            .len(),
        1,
        "a pointer needs no object"
    );
}
