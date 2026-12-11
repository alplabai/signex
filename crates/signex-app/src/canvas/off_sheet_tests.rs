//! #3845: a placement ghost or a dragged selection partly outside the
//! sheet's inner border is outlined in the warning ink, and a drag past it
//! tells the status bar; all inside, neither.

use iced::widget::canvas::Program as _;
use iced::{Event, mouse};
use signex_engine::PlacementPayload;
use signex_output::erc_layout::BorderObject;
use signex_types::schematic::{
    Aabb, FillType, Graphic, LibGraphic, LibSymbol, Point, SchematicSheet, SelectedItem,
    SelectedKind, Symbol,
};
use signex_types::theme::ThemeId;
use uuid::Uuid;

use super::{OffSheetView, ghost_outline_ink, selection_outside};
use crate::canvas::move_pick::tests::{BOUNDS, screen, slot_with_wire};
use crate::canvas::tests::test_prefs;
use crate::canvas::{CanvasSlot, CanvasState, PlacementGhost, SchematicCanvas};
use crate::kit::off_sheet_ink::OffSheetInk;

/// The border the tests check against.
pub(crate) const BORDER: Aabb = Aabb {
    min_x: 10.0,
    min_y: 10.0,
    max_x: 200.0,
    max_y: 150.0,
};

/// A library part whose body is the rectangle x -5..5, y -2..4 (Y up): on
/// the sheet, x -5..5 and y -4..2 around where it is placed.
pub(crate) fn boxed_lib() -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "T:Box" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-5.0, -2.0),
            end: Point::new(5.0, 4.0),
            width: 0.25,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    lib
}

/// The boxed part placed at `at`, with its library body on `sheet`.
pub(crate) fn place_boxed_part(sheet: &mut SchematicSheet, at: Point) -> Uuid {
    let lib = boxed_lib();
    let part = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: lib.id.clone(),
        reference: "R1".into(),
        position: at,
        ..Symbol::default()
    };
    let id = part.uuid;
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols.push(part);
    id
}

/// The ghost of the boxed part, its origin on the part's anchor.
pub(crate) fn boxed_ghost() -> PlacementGhost {
    let mut fragment = SchematicSheet::default();
    place_boxed_part(&mut fragment, Point::new(0.0, 0.0));
    PlacementGhost::new(&PlacementPayload::new(fragment))
}

#[test]
fn a_ghost_partly_outside_the_border_is_outlined_in_the_warning_ink() {
    let ghost = boxed_ghost();
    let ink = OffSheetInk::for_theme(ThemeId::GraphiteLight);
    // The body spans x 7..17: past the border's left edge at 10.
    let anchor = (12.0, 80.0);

    let outside = ghost.is_outside(&BORDER, anchor);

    assert!(outside, "the body crosses the left edge");
    assert_eq!(ghost_outline_ink(outside, &ink), Some(ink.ghost));
}

#[test]
fn a_ghost_wholly_outside_the_border_is_outlined_in_the_warning_ink() {
    let ghost = boxed_ghost();
    let ink = OffSheetInk::for_theme(ThemeId::GraphiteDark);

    let outside = ghost.is_outside(&BORDER, (300.0, 300.0));

    assert!(outside);
    assert_eq!(ghost_outline_ink(outside, &ink), Some(ink.ghost));
}

#[test]
fn a_ghost_fully_inside_the_border_keeps_its_normal_look() {
    let ghost = boxed_ghost();
    let ink = OffSheetInk::for_theme(ThemeId::GraphiteLight);

    let outside = ghost.is_outside(&BORDER, (100.0, 80.0));

    assert!(!outside);
    assert_eq!(ghost_outline_ink(outside, &ink), None);
}

/// A part, a wire and a label of a sheet, at their places.
fn objects() -> Vec<BorderObject> {
    let object = |n: u128, kind, bounds| BorderObject {
        item: SelectedItem::new(Uuid::from_u128(n), kind),
        bounds,
    };
    vec![
        object(1, SelectedKind::Symbol, Aabb::new(95.0, 76.0, 105.0, 82.0)),
        object(2, SelectedKind::Wire, Aabb::new(20.0, 30.0, 60.0, 30.0)),
        object(3, SelectedKind::Label, Aabb::new(100.0, 48.0, 104.0, 49.85)),
    ]
}

#[test]
fn a_dragged_part_wire_or_label_past_the_border_is_outside_and_inside_it_is_not() {
    let objects = objects();
    for object in &objects {
        let selected = [object.item];
        assert!(
            !selection_outside(&objects, &selected, (0.0, 0.0), &BORDER),
            "{:?} where it stands is inside",
            object.item.kind
        );
        assert!(
            selection_outside(&objects, &selected, (-100.0, 0.0), &BORDER),
            "{:?} dragged 100 mm left is past the border",
            object.item.kind
        );
        assert!(
            selection_outside(&objects, &selected, (0.0, 130.0), &BORDER),
            "{:?} dragged 130 mm down is past the border",
            object.item.kind
        );
    }
    // Only what is dragged counts: the part far left does not move the wire.
    let wire = [objects[1].item];
    assert!(!selection_outside(&objects, &wire, (10.0, 0.0), &BORDER));
}

/// One event through the canvas with the off-sheet cue of `border` on.
fn send(slot: &CanvasSlot, state: &mut CanvasState, event: Event, at: iced::Point, border: Aabb) {
    let overrides = std::collections::HashMap::new();
    let filters: std::collections::HashSet<_> = crate::active_bar::SelectionFilter::ALL
        .iter()
        .copied()
        .collect();
    let wire = slot.selected[0];
    let objects = [BorderObject {
        item: wire,
        bounds: Aabb::new(10.0, 10.0, 30.0, 10.0),
    }];
    let prefs = crate::canvas::CanvasViewPrefs {
        off_sheet: OffSheetView {
            border: Some(border),
            objects: &objects,
            outside: &[],
            ink: OffSheetInk::for_theme(ThemeId::GraphiteLight),
        },
        ..test_prefs(&overrides, &filters)
    };
    let view = SchematicCanvas::new(slot, prefs);
    let _action = view.update(state, &event, BOUNDS, mouse::Cursor::Available(at));
}

#[test]
fn a_drag_that_takes_a_wire_past_the_border_tells_the_status_bar_until_it_is_back() {
    let mut slot = slot_with_wire();
    let hit = crate::schematic_runtime::hit_test::hit_test(
        slot.active_snapshot().expect("snapshot"),
        &Default::default(),
        20.0,
        10.0,
    )
    .expect("the wire is under (20, 10)");
    slot.selected = vec![hit];
    let border = Aabb::new(5.0, 5.0, 200.0, 150.0);
    let mut state = CanvasState::default();
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let start = screen(&slot, 20.0, 10.0);
    send(&slot, &mut state, press, start, border);

    // 10 mm left: the wire's start end lands near x 0, past the border.
    let left = screen(&slot, 10.0, 10.0);
    let moved = Event::Mouse(mouse::Event::CursorMoved { position: left });
    send(&slot, &mut state, moved, left, border);
    assert!(state.move_dragging, "precondition: the drag is live");
    assert!(slot.move_off_sheet.get(), "the wire is past the border");

    // Back to 5 mm right of where it started: all inside again.
    let right = screen(&slot, 25.0, 10.0);
    let moved = Event::Mouse(mouse::Event::CursorMoved { position: right });
    send(&slot, &mut state, moved, right, border);
    assert!(!slot.move_off_sheet.get(), "the wire is back inside");
}
