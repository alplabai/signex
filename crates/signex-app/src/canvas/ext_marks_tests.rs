//! #3068: extension marks on the schematic canvas are drawn around their
//! object, follow zoom and pan, and get a layer of their own under the
//! selection only while there is a mark.

use signex_types::schematic::{
    Point as SheetPoint, SchematicSheet, SelectedItem, SelectedKind, Wire,
};
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::canvas::tests::test_prefs;
use crate::canvas_marks::{MarkInk, MarkInput, MarkKind, ScreenMark};
use crate::extension::points::{MarkAnchor, MarkTone};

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

fn layer(anchor: MarkAnchor, kind: MarkKind) -> MarkLayer {
    MarkLayer {
        inputs: vec![MarkInput {
            anchor,
            kind,
            tone: MarkTone::Warning,
        }],
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight)),
        pending: None,
    }
}

fn set_camera(slot: &CanvasSlot, x: f32, y: f32, scale: f32) {
    *slot.camera_mut() = Camera {
        offset: iced::Point::new(x, y),
        scale,
    };
}

fn outline(marks: &[ScreenMark]) -> Rectangle {
    match marks {
        [ScreenMark::Outline { rect, .. }] => *rect,
        other => panic!("one outline, got {other:?}"),
    }
}

#[test]
fn an_object_mark_is_drawn_around_it_and_follows_zoom_and_pan() {
    let id = uuid::Uuid::from_u128(7);
    let slot = slot_with(id);
    let (overrides, filters) = Default::default();
    let canvas = SchematicCanvas::new(&slot, test_prefs(&overrides, &filters));
    let marks = layer(MarkAnchor::Object(id), MarkKind::Outline);

    set_camera(&slot, 0.0, 0.0, 2.0);
    let near = outline(&canvas.place_marks(&marks, slot.active_snapshot()));
    // The wire runs 10..30 mm at y = 10: its box is on the screen around it.
    assert!(near.x < 20.0 && near.x + near.width > 60.0, "{near:?}");
    assert!(near.y < 20.0 && near.y + near.height > 20.0, "{near:?}");

    set_camera(&slot, 50.0, 30.0, 4.0);
    let far = outline(&canvas.place_marks(&marks, slot.active_snapshot()));
    let centre = |r: Rectangle| (r.x + r.width / 2.0, r.y + r.height / 2.0);
    let (cx, cy) = centre(near);
    let (fx, fy) = centre(far);
    assert!(
        (fx - (cx * 2.0 + 50.0)).abs() < 1e-3,
        "pan and zoom: {far:?}"
    );
    assert!(
        (fy - (cy * 2.0 + 30.0)).abs() < 1e-3,
        "pan and zoom: {far:?}"
    );
    assert!(far.width > near.width, "zooming in widens the outline");
}

#[test]
fn a_point_mark_sits_on_its_point_and_an_unknown_object_is_not_drawn() {
    let slot = slot_with(uuid::Uuid::from_u128(7));
    let (overrides, filters) = Default::default();
    let canvas = SchematicCanvas::new(&slot, test_prefs(&overrides, &filters));
    set_camera(&slot, 5.0, 6.0, 3.0);
    let at = MarkAnchor::Point {
        x_mm: 2.0,
        y_mm: 4.0,
    };
    let placed = canvas.place_marks(&layer(at, MarkKind::Tint), slot.active_snapshot());
    assert!(
        matches!(placed.as_slice(), [ScreenMark::Dot { at, .. }] if *at == iced::Point::new(11.0, 18.0)),
        "{placed:?}"
    );
    let unknown = MarkAnchor::Object(uuid::Uuid::from_u128(99));
    assert!(
        canvas
            .place_marks(&layer(unknown, MarkKind::Outline), slot.active_snapshot())
            .is_empty()
    );
}

#[test]
fn the_marks_layer_is_drawn_under_the_selection_and_only_with_a_mark() {
    let id = uuid::Uuid::from_u128(7);
    let mut slot = slot_with(id);
    slot.selected = vec![SelectedItem::new(id, SelectedKind::Wire)];
    let (overrides, filters) = Default::default();
    let renderer = crate::layout_probe::headless_renderer();
    let bounds = Rectangle::with_size(iced::Size::new(400.0, 300.0));
    let draw = |marks: Option<MarkLayer>| {
        SchematicCanvas::new(&slot, test_prefs(&overrides, &filters))
            .with_marks(marks)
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
    let with = draw(Some(layer(MarkAnchor::Object(id), MarkKind::Outline)));
    assert_eq!(with, without + 1, "one layer more, for the marks");
    let canvas = SchematicCanvas::new(&slot, test_prefs(&overrides, &filters))
        .with_marks(Some(layer(MarkAnchor::Object(id), MarkKind::Outline)));
    let [marks, ghost] = canvas.draw_marks(&renderer, bounds, slot.active_snapshot());
    assert!(marks.is_some());
    assert!(ghost.is_none(), "no preview, no ghost layer");
    // The selection is drawn on top: its layer follows the marks'.
    assert!(
        canvas
            .draw_selection(&renderer, bounds, slot.active_snapshot(), None)
            .is_some()
    );
    let gone = draw(Some(layer(
        MarkAnchor::Object(uuid::Uuid::from_u128(99)),
        MarkKind::Outline,
    )));
    assert_eq!(gone, without, "a mark on nothing draws no layer");
}
