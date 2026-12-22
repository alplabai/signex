//! Extension overlays on the schematic canvas reach its drawn geometry:
//! placed with the live camera, an object's ghost on the object, and a layer
//! of their own above the marks only while there is an overlay.

use signex_types::schematic::{Point as SheetPoint, SchematicSheet, Wire};
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::canvas::tests::test_prefs;
use crate::canvas_marks::MarkInk;
use crate::canvas_overlays::{OverlayInput, ScreenShape};
use crate::extension::points::{
    CanvasOverlay, MarkTone, OverlayPoint, OverlayShape, OverlayStroke,
};

fn wire(id: uuid::Uuid) -> Wire {
    Wire {
        color: None,
        uuid: id,
        start: SheetPoint::new(10.0, 10.0),
        end: SheetPoint::new(30.0, 10.0),
        stroke_width: 0.0,
        unknown_columns: Default::default(),
        locked: false,
    }
}

fn slot_with(id: uuid::Uuid) -> CanvasSlot {
    let sheet = SchematicSheet {
        wires: vec![wire(id)],
        ..Default::default()
    };
    let mut slot = CanvasSlot::new();
    slot.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
    ));
    slot
}

fn layer(shapes: Vec<OverlayShape>, stroke: OverlayStroke) -> OverlayLayer {
    OverlayLayer {
        inputs: shapes
            .into_iter()
            .map(|shape| OverlayInput {
                overlay: CanvasOverlay::new(shape, stroke, MarkTone::Info),
                label: None,
            })
            .collect(),
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight)),
    }
}

fn set_camera(slot: &CanvasSlot, x: f32, y: f32, scale: f32) {
    *slot.camera_mut() = Camera {
        offset: iced::Point::new(x, y),
        scale,
    };
}

fn ghost(object: uuid::Uuid) -> OverlayShape {
    OverlayShape::ObjectGhost {
        object,
        offset_mm: OverlayPoint::new(10.0, 5.0),
    }
}

#[test]
fn an_overlays_shapes_reach_the_sheet_canvas_geometry() {
    let id = uuid::Uuid::from_u128(7);
    let slot = slot_with(id);
    let (overrides, filters) = Default::default();
    let canvas = SchematicCanvas::new(&slot, test_prefs(&overrides, &filters));
    let shapes = vec![
        OverlayShape::Pointer {
            at: OverlayPoint::new(2.0, 4.0),
            label: None,
        },
        ghost(id),
        ghost(uuid::Uuid::from_u128(99)),
    ];
    let overlays = layer(shapes, OverlayStroke::Dashed);

    set_camera(&slot, 5.0, 6.0, 3.0);
    let placed = canvas.place_overlays(&overlays, slot.active_snapshot());
    let [pointer, moved] = placed.as_slice() else {
        panic!("a pointer and the ghost of the held object, got {placed:?}");
    };
    assert!(
        matches!(&pointer.shape, ScreenShape::Pointer { tip, .. } if *tip == iced::Point::new(11.0, 18.0)),
        "{pointer:?}"
    );
    // The wire runs 10..30 mm at y = 10; its ghost is 10 mm right, 5 down.
    let ScreenShape::Rect { rect } = &moved.shape else {
        panic!("a ghost is a box, got {moved:?}");
    };
    // At 3 px per mm and the pan (5, 6): x of 20 mm is 65, y of 15 mm is 51.
    assert!(
        (rect.x - 65.0).abs() <= 3.0,
        "the box starts 10 mm right of the wire's start: {rect:?}"
    );
    assert!(
        (rect.y - 51.0).abs() <= 6.0,
        "and 5 mm below the wire's line: {rect:?}"
    );
    assert!(rect.width > 50.0, "as wide as the 20 mm wire: {rect:?}");
    assert!(moved.dashed && pointer.dashed);

    // Zoom and pan move the same shapes.
    set_camera(&slot, 50.0, 30.0, 4.0);
    let far = canvas.place_overlays(&overlays, slot.active_snapshot());
    assert!(
        matches!(&far[0].shape, ScreenShape::Pointer { tip, .. } if *tip == iced::Point::new(58.0, 46.0)),
        "{far:?}"
    );
}

#[test]
fn the_overlays_layer_is_drawn_above_the_marks_and_only_with_an_overlay() {
    let id = uuid::Uuid::from_u128(7);
    let slot = slot_with(id);
    let (overrides, filters) = Default::default();
    let renderer = crate::layout_probe::headless_renderer();
    let bounds = Rectangle::with_size(iced::Size::new(400.0, 300.0));
    let draw = |overlays: Option<OverlayLayer>| {
        SchematicCanvas::new(&slot, test_prefs(&overrides, &filters))
            .with_overlays(overlays)
            .draw_surface(
                &CanvasState::default(),
                &renderer,
                bounds,
                mouse::Cursor::Unavailable,
                false,
            )
            .layers
            .len()
    };
    let without = draw(None);
    let with = draw(Some(layer(vec![ghost(id)], OverlayStroke::Solid)));
    assert_eq!(with, without + 1, "one layer more, for the overlays");
    let gone = draw(Some(layer(
        vec![ghost(uuid::Uuid::from_u128(99))],
        OverlayStroke::Solid,
    )));
    assert_eq!(gone, without, "an overlay on nothing draws no layer");
}
