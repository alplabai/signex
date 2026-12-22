//! The pending ghost of an edit preview: what it holds of the previewed
//! sheet, and that the canvas draws it in a layer of its own and only while
//! there is one.

use signex_types::schematic::{Point as SheetPoint, SchematicSheet, Wire};
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::canvas::tests::test_prefs;
use crate::canvas_marks::MarkInk;

fn wire_at(id: u128, y: f64) -> Wire {
    Wire {
        color: None,
        uuid: uuid::Uuid::from_u128(id),
        start: SheetPoint::new(10.0, y),
        end: SheetPoint::new(30.0, y),
        stroke_width: 0.0,
        unknown_columns: Default::default(),
        locked: false,
    }
}

fn sheet_of(wires: Vec<Wire>) -> SchematicSheet {
    SchematicSheet {
        wires,
        ..Default::default()
    }
}

/// The sheet a preview ran on (wires 1 and 2) and the copy the edits left:
/// wire 1 moved, wire 2 deleted, wire 3 placed.
fn base_and_copy() -> (SchematicSheet, SchematicSheet) {
    let base = sheet_of(vec![wire_at(1, 10.0), wire_at(2, 20.0)]);
    let copy = sheet_of(vec![wire_at(1, 15.0), wire_at(3, 40.0)]);
    (base, copy)
}

fn id(n: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128(n)
}

#[test]
fn the_ghost_holds_what_the_edits_add_and_change_and_names_what_they_remove() {
    let (base, copy) = base_and_copy();
    let diff = ghost_diff(&base, &copy);
    assert_eq!(diff.added, vec![id(3)]);
    assert_eq!(diff.changed, vec![id(1)]);
    assert_eq!(diff.removed, vec![id(2)]);
    let mut held: Vec<_> = diff.sheet.wires.iter().map(|wire| wire.uuid).collect();
    held.sort();
    assert_eq!(held, vec![id(1), id(3)], "only the added and changed items");
}

#[test]
fn a_copy_the_edits_left_alone_has_an_empty_ghost() {
    let (base, _) = base_and_copy();
    let diff = ghost_diff(&base, &base.clone());
    assert!(diff.added.is_empty() && diff.changed.is_empty() && diff.removed.is_empty());
    assert!(diff.sheet.wires.is_empty());
}

fn slot_of(sheet: &SchematicSheet) -> CanvasSlot {
    let mut slot = CanvasSlot::new();
    slot.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet(sheet),
    ));
    slot
}

fn layer_with(ghost: Option<PendingGhost>) -> MarkLayer {
    MarkLayer {
        inputs: Vec::new(),
        ink: MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteLight)),
        pending: ghost,
    }
}

#[test]
fn the_ghost_is_drawn_in_a_layer_of_its_own_and_only_while_there_is_one() {
    let (base, copy) = base_and_copy();
    let slot = slot_of(&base);
    let (overrides, filters) = Default::default();
    let renderer = crate::layout_probe::headless_renderer();
    let bounds = Rectangle::with_size(iced::Size::new(400.0, 300.0));
    let draw = |layer: Option<MarkLayer>| {
        SchematicCanvas::new(&slot, test_prefs(&overrides, &filters))
            .with_marks(layer)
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
    assert_eq!(draw(Some(layer_with(None))), without, "no ghost, no layer");
    let ghost = PendingGhost::of(ghost_diff(&base, &copy));
    let with = draw(Some(layer_with(Some(ghost.clone()))));
    assert_eq!(with, without + 1, "one layer more, for the ghost");

    let canvas = SchematicCanvas::new(&slot, test_prefs(&overrides, &filters))
        .with_marks(Some(layer_with(Some(ghost))));
    let [marks, drawn] = canvas.draw_marks(&renderer, bounds, slot.active_snapshot());
    assert!(
        marks.is_none(),
        "the ghost is not one of the extension's marks"
    );
    assert!(drawn.is_some());
}
