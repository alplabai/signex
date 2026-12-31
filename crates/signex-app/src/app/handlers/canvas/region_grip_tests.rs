//! The resize grips of a sheet symbol and of a Net Blanket or Compile Mask
//! region (#4142), driven like `shape_grip_tests`. A region keeps the
//! opposite corner or edge. A sheet symbol's right and bottom grips keep its
//! top-left corner, as its Properties Size row does, and its right and
//! bottom entries travel with their edges; its left and top grips move the
//! corner with their edge, and only the moved edges' entries travel. A drop
//! is one undo step.

use signex_types::schematic::{
    ChildSheet, FillType, Point, SchDirective, SchematicSheet, SelectedItem, SelectedKind, SheetPin,
};

use super::drag_every_kind_tests::app_with_sheet;
use super::harness_grip_tests::{assert_near, drag};
use super::placement_tests::{doc, grid};
use crate::app::{EditMsg, Message, Signex};
use crate::canvas::GripDrop;

const ID: uuid::Uuid = uuid::Uuid::from_u128(9);

fn pin(id: u128, name: &str, at: Point) -> SheetPin {
    SheetPin {
        uuid: uuid::Uuid::from_u128(id),
        name: name.into(),
        direction: "input".into(),
        position: at,
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    }
}

/// A 16 x 12 step sheet symbol at (40, 40): `IN` on the left, `OUT` on the
/// right, `B` on the bottom.
fn child_sheet() -> ChildSheet {
    ChildSheet {
        uuid: ID,
        name: "Power".into(),
        filename: "power.snxsch".into(),
        position: grid(40.0, 40.0),
        size: (grid(16.0, 0.0).x, grid(0.0, 12.0).y),
        stroke_width: 0.15,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![
            pin(10, "IN", grid(40.0, 44.0)),
            pin(11, "OUT", grid(56.0, 44.0)),
            pin(12, "B", grid(48.0, 52.0)),
        ],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

fn blanket() -> SchDirective {
    let class = Some("POWER".to_string());
    let rules = vec!["builtin::unused_pin".to_string()];
    let mut directive =
        super::blanket_directive(ID, grid(40.0, 40.0), grid(50.0, 46.0), class, rules);
    directive.set_uuid(ID);
    directive
}

fn compile_mask() -> SchDirective {
    let mut directive = super::compile_mask_directive(ID, grid(40.0, 40.0), grid(50.0, 46.0));
    directive.set_uuid(ID);
    directive
}

/// A snapping app showing `sheet`, its object `kind` selected.
fn app_with_selected(sheet: SchematicSheet, kind: SelectedKind) -> Signex {
    let mut app = app_with_sheet(sheet);
    app.interaction_state.active_canvas_mut().selected = vec![SelectedItem::new(ID, kind)];
    app
}

fn assert_dropped(message: Option<Message>) {
    assert!(
        matches!(
            message,
            Some(Message::Edit(EditMsg::GripDropped(
                GripDrop::ChildSheet(_) | GripDrop::Directive(_)
            )))
        ),
        "the release drops the grip: {message:?}"
    );
}

/// `child`, dragged by the grip at `from` to `to`, committed, then put back
/// by one undo; the committed sheet symbol.
fn drag_child_and_undo(child: &ChildSheet, from: Point, to: Point) -> ChildSheet {
    let mut sheet = SchematicSheet::default();
    sheet.child_sheets.push(child.clone());
    let mut app = app_with_selected(sheet, SelectedKind::ChildSheet);
    assert_dropped(drag(&mut app, from, to));
    let after = doc(&app).child_sheets[0].clone();
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(&doc(&app).child_sheets[0], child, "one undo puts it back");
    after
}

/// `directive`, dragged by the grip at `from` to `to`, committed, then put
/// back by one undo; the committed directive.
fn drag_region_and_undo(directive: &SchDirective, from: Point, to: Point) -> SchDirective {
    let mut sheet = SchematicSheet::default();
    sheet.directives.push(directive.clone());
    let mut app = app_with_selected(sheet, SelectedKind::Directive);
    assert_dropped(drag(&mut app, from, to));
    let after = doc(&app).directives[0].clone();
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(&doc(&app).directives[0], directive, "one undo puts it back");
    after
}

fn corners(directive: &SchDirective) -> (Point, Point) {
    match directive {
        SchDirective::Blanket { start, end, .. } | SchDirective::CompileMask { start, end, .. } => {
            (*start, *end)
        }
        other => panic!("not a region: {other:?}"),
    }
}

fn pin_at(child: &ChildSheet, name: &str) -> Point {
    let found = child.pins.iter().find(|p| p.name == name);
    found.expect("the entry").position
}

#[test]
fn a_sheet_symbol_corner_drag_keeps_its_top_left_and_moves_its_edge_entries() {
    let child = child_sheet();
    let after = drag_child_and_undo(&child, grid(56.0, 52.0), grid(60.0, 54.0));
    assert_near(after.position, child.position, "the top-left corner stays");
    assert_near(
        Point::new(after.size.0, after.size.1),
        grid(20.0, 14.0),
        "the corner follows",
    );
    assert_near(pin_at(&after, "IN"), grid(40.0, 44.0), "a left entry stays");
    assert_near(
        pin_at(&after, "OUT"),
        grid(60.0, 44.0),
        "a right entry follows",
    );
    assert_near(
        pin_at(&after, "B"),
        grid(48.0, 54.0),
        "a bottom entry follows",
    );
}

#[test]
fn a_sheet_symbol_edge_drag_moves_that_edge_alone() {
    let child = child_sheet();
    let after = drag_child_and_undo(&child, grid(56.0, 46.0), grid(62.0, 49.0));
    assert_near(
        Point::new(after.size.0, after.size.1),
        grid(22.0, 12.0),
        "only the right edge moves",
    );
    assert_near(
        pin_at(&after, "B"),
        grid(48.0, 52.0),
        "the bottom entry stays",
    );
}

#[test]
fn a_sheet_symbol_never_shrinks_below_its_least_edge() {
    let mut child = child_sheet();
    child.pins.clear();
    let after = drag_child_and_undo(&child, grid(48.0, 52.0), grid(48.0, 30.0));
    assert!(
        (after.size.1 - signex_engine::MIN_CHILD_SHEET_EDGE_MM).abs() < 1e-6,
        "the least edge: {}",
        after.size.1
    );
}

#[test]
fn a_blanket_corner_drag_keeps_the_opposite_corner_and_its_parameters() {
    let b = blanket();
    let after = drag_region_and_undo(&b, grid(40.0, 40.0), grid(36.0, 37.0));
    let (start, end) = corners(&after);
    assert_near(start, grid(36.0, 37.0), "the corner follows");
    assert_near(end, grid(50.0, 46.0), "the opposite corner stays");
    let mut expected = after.clone();
    expected.map_points(|_| Point::ZERO);
    let mut original = b.clone();
    original.map_points(|_| Point::ZERO);
    assert_eq!(expected, original, "only the region changes");
}

#[test]
fn a_compile_mask_edge_drag_moves_that_edge_alone() {
    let m = compile_mask();
    let after = drag_region_and_undo(&m, grid(50.0, 43.0), grid(55.0, 41.0));
    let (start, end) = corners(&after);
    assert_near(start, grid(40.0, 40.0), "the other edges stay");
    assert_near(end, grid(55.0, 46.0), "only the right edge moves");
}

/// [`child_sheet`] with `T` on its top edge too.
fn child_sheet_with_top_entry() -> ChildSheet {
    let mut child = child_sheet();
    child.pins.push(pin(13, "T", grid(44.0, 40.0)));
    child
}

/// The committed top-left corner and size of `child`, in grid steps.
fn assert_bounds(child: &ChildSheet, corner: Point, size: Point) {
    assert_near(child.position, corner, "the top-left corner");
    let steps = Point::new(child.size.0, child.size.1);
    assert_near(steps, size, "the size");
}

#[test]
fn a_sheet_symbol_left_drag_moves_its_corner_and_its_left_entries_alone() {
    let child = child_sheet_with_top_entry();
    let after = drag_child_and_undo(&child, grid(40.0, 46.0), grid(36.0, 47.0));
    assert_bounds(&after, grid(36.0, 40.0), grid(20.0, 12.0));
    assert_near(pin_at(&after, "IN"), grid(36.0, 44.0), "left follows");
    assert_near(pin_at(&after, "OUT"), grid(56.0, 44.0), "right stays");
    assert_near(pin_at(&after, "B"), grid(48.0, 52.0), "bottom stays");
    assert_near(pin_at(&after, "T"), grid(44.0, 40.0), "top stays");
}

#[test]
fn a_sheet_symbol_top_drag_moves_its_corner_and_its_top_entries_alone() {
    let child = child_sheet_with_top_entry();
    let after = drag_child_and_undo(&child, grid(48.0, 40.0), grid(47.0, 37.0));
    assert_bounds(&after, grid(40.0, 37.0), grid(16.0, 15.0));
    assert_near(pin_at(&after, "T"), grid(44.0, 37.0), "top follows");
    assert_near(pin_at(&after, "IN"), grid(40.0, 44.0), "left stays");
    assert_near(pin_at(&after, "OUT"), grid(56.0, 44.0), "right stays");
    assert_near(pin_at(&after, "B"), grid(48.0, 52.0), "bottom stays");
}

#[test]
fn a_sheet_symbol_top_left_drag_moves_both_edges_and_their_entries() {
    let child = child_sheet_with_top_entry();
    let after = drag_child_and_undo(&child, grid(40.0, 40.0), grid(38.0, 36.0));
    assert_bounds(&after, grid(38.0, 36.0), grid(18.0, 16.0));
    assert_near(pin_at(&after, "IN"), grid(38.0, 44.0), "left follows");
    assert_near(pin_at(&after, "T"), grid(44.0, 36.0), "top follows");
    assert_near(pin_at(&after, "OUT"), grid(56.0, 44.0), "right stays");
    assert_near(pin_at(&after, "B"), grid(48.0, 52.0), "bottom stays");
}

#[test]
fn a_sheet_symbol_left_drag_past_a_top_entry_is_refused() {
    let child = child_sheet_with_top_entry();
    let mut sheet = SchematicSheet::default();
    sheet.child_sheets.push(child.clone());
    let mut app = app_with_selected(sheet, SelectedKind::ChildSheet);
    assert_dropped(drag(&mut app, grid(40.0, 46.0), grid(46.0, 46.0)));
    assert_eq!(&doc(&app).child_sheets[0], &child, "nothing changed");
}

#[test]
fn a_sheet_symbol_left_drag_keeps_its_right_edge_and_its_least_edge() {
    let mut child = child_sheet();
    child.pins.clear();
    let after = drag_child_and_undo(&child, grid(40.0, 46.0), grid(70.0, 46.0));
    let min = signex_engine::MIN_CHILD_SHEET_EDGE_MM;
    assert!(
        (after.size.0 - min).abs() < 1e-6,
        "the least edge: {}",
        after.size.0
    );
    let right = after.position.x + after.size.0;
    assert!(
        (right - grid(56.0, 0.0).x).abs() < 1e-6,
        "the right edge stays: {right}"
    );
}
