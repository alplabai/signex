//! #3068: extension marks on the schematic canvas are drawn around their
//! object, follow zoom and pan, and get a layer of their own under the
//! selection only while there is a mark.

use signex_types::schematic::{
    HAlign, Point as SheetPoint, SchematicSheet, SelectedItem, SelectedKind, Symbol, TextProp,
    VAlign, Wire,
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

fn field(at: SheetPoint, justify_v: VAlign) -> TextProp {
    TextProp {
        position: at,
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        justify_h: HAlign::Left,
        justify_v,
        hidden: false,
    }
}

/// A part at (50, 50) mm, no library body (a placeholder box 5.6 mm tall),
/// its designator ending 10 mm above it and its value starting 10 mm below.
fn part_slot(id: uuid::Uuid, designator_hidden: bool) -> CanvasSlot {
    sheet_slot(&part_sheet(id, designator_hidden))
}

fn sheet_slot(sheet: &SchematicSheet) -> CanvasSlot {
    let mut slot = CanvasSlot::new();
    slot.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet(sheet),
    ));
    slot
}

/// The sheet of [`part_slot`].
fn part_sheet(id: uuid::Uuid, designator_hidden: bool) -> SchematicSheet {
    let mut designator = field(SheetPoint::new(50.0, 40.0), VAlign::Bottom);
    designator.hidden = designator_hidden;
    SchematicSheet {
        symbols: vec![Symbol {
            uuid: id,
            reference: "R1".into(),
            value: "10k".into(),
            position: SheetPoint::new(50.0, 50.0),
            ref_text: Some(designator),
            val_text: Some(field(SheetPoint::new(50.0, 60.0), VAlign::Top)),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// #4150: a group mark on a part frames its designator and value with its
/// body; an outline on it frames the body alone; a hidden text is left out.
#[test]
fn a_group_mark_on_a_part_frames_its_designator_and_value() {
    let id = uuid::Uuid::from_u128(11);
    let slot = part_slot(id, false);
    let (overrides, filters) = Default::default();
    let canvas = SchematicCanvas::new(&slot, test_prefs(&overrides, &filters));
    let snapshot = slot.active_snapshot();

    let Some(body) = canvas.object_world_box(id, snapshot) else {
        panic!("the part has a box");
    };
    assert!(body[1] > 45.0 && body[3] < 55.0, "the body alone: {body:?}");
    let Some(group) = canvas.object_group_box(id, snapshot) else {
        panic!("the part has a group box");
    };
    assert!(group[1] < 41.0, "the designator above is inside: {group:?}");
    assert!(group[3] > 59.0, "the value below is inside: {group:?}");
    assert!(group[0] <= body[0] && group[2] >= body[2], "{group:?}");

    set_camera(&slot, 0.0, 0.0, 4.0);
    let group_mark = canvas.place_marks(&layer(MarkAnchor::Object(id), MarkKind::Group), snapshot);
    let outline_mark =
        outline(&canvas.place_marks(&layer(MarkAnchor::Object(id), MarkKind::Outline), snapshot));
    let [ScreenMark::Group { rect, .. }] = group_mark.as_slice() else {
        panic!("one group: {group_mark:?}");
    };
    // Both pads are an outline's here (the layer is not sized), so only the
    // framed box differs: at least the 12 mm the texts add, at 4 px per mm.
    assert!(
        rect.height > outline_mark.height + 4.0 * 12.0,
        "{rect:?} vs {outline_mark:?}"
    );

    let hidden = part_slot(id, true);
    let canvas = SchematicCanvas::new(&hidden, test_prefs(&overrides, &filters));
    let Some(group) = canvas.object_group_box(id, hidden.active_snapshot()) else {
        panic!("the part has a group box");
    };
    assert!(
        group[1] > 45.0,
        "a hidden designator is left out: {group:?}"
    );
    assert!(group[3] > 59.0, "the value stays in: {group:?}");
}

/// One group mark on a part and a wire draws one box around both, the part
/// framed with its designator and value as a group on it alone frames it.
#[test]
fn one_group_mark_frames_a_part_with_its_texts_and_a_wire_in_one_box() {
    let (part, run) = (uuid::Uuid::from_u128(11), uuid::Uuid::from_u128(12));
    let mut sheet = part_sheet(part, false);
    sheet.wires = vec![wire(run)];
    let slot = sheet_slot(&sheet);
    let (overrides, filters) = Default::default();
    let canvas = SchematicCanvas::new(&slot, test_prefs(&overrides, &filters));
    let snapshot = slot.active_snapshot();
    set_camera(&slot, 0.0, 0.0, 4.0);

    let both = MarkAnchor::Objects(vec![part, run]);
    let placed = canvas.place_marks(&layer(both, MarkKind::Group), snapshot);
    let [ScreenMark::Group { rect, .. }] = placed.as_slice() else {
        panic!("one group: {placed:?}");
    };
    let alone = canvas.place_marks(&layer(MarkAnchor::Object(part), MarkKind::Group), snapshot);
    let [
        ScreenMark::Group {
            rect: part_rect, ..
        },
    ] = alone.as_slice()
    else {
        panic!("one group: {alone:?}");
    };
    // The wire runs 10..30 mm at y = 10; the part's value ends below 59 mm.
    assert!(rect.x < 4.0 * 10.0 && rect.y < 4.0 * 10.0, "{rect:?}");
    assert!(rect.y + rect.height > 4.0 * 59.0, "{rect:?}");
    assert!(
        rect.x <= part_rect.x
            && rect.y <= part_rect.y
            && rect.x + rect.width >= part_rect.x + part_rect.width
            && rect.y + rect.height >= part_rect.y + part_rect.height,
        "the part's own group box is inside: {rect:?} vs {part_rect:?}"
    );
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
