//! The resize grips of the graphic shapes (#4142), driven like
//! `harness_grip_tests`: the real canvas program turns the pointer events into
//! messages and `Signex::update` handles them. A box keeps the opposite
//! corner or edge, a radius keeps the centre, an arc end keeps the other end,
//! lengths land on the grid and never below one step, and a drop is one undo
//! step.

use signex_types::schematic::{
    CurveShape, FillType, Point, SchCurve, SchDrawing, SchematicSheet, SelectedItem, SelectedKind,
    circumcircle,
};

use super::drag_every_kind_tests::app_with_sheet;
use super::harness_grip_tests::{assert_near, drag};
use super::placement_tests::{doc, grid};
use crate::app::{EditMsg, Message, Signex};
use crate::canvas::GripDrop;

const ID: uuid::Uuid = uuid::Uuid::from_u128(7);

/// One grid step of the test sheet.
fn step() -> f64 {
    grid(1.0, 0.0).x
}

/// A snapping app showing `drawing`, selected.
fn app_with_selected(drawing: SchDrawing) -> Signex {
    let mut sheet = SchematicSheet::default();
    sheet.drawings.push(drawing);
    let mut app = app_with_sheet(sheet);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(ID, SelectedKind::Drawing)];
    app
}

fn placed(app: &Signex) -> SchDrawing {
    doc(app).drawings[0].clone()
}

fn assert_dropped(message: Option<Message>) {
    assert!(
        matches!(
            message,
            Some(Message::Edit(EditMsg::GripDropped(GripDrop::Drawing(_))))
        ),
        "the release drops the grip: {message:?}"
    );
}

/// `drawing`, dragged by the grip at `from` to `to`, committed, then put
/// back by one undo; the committed drawing.
fn drag_and_undo(drawing: &SchDrawing, from: Point, to: Point) -> SchDrawing {
    let mut app = app_with_selected(drawing.clone());
    assert_dropped(drag(&mut app, from, to));
    let after = placed(&app);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(&placed(&app), drawing, "one undo puts the shape back");
    after
}

fn rect(start: Point, end: Point) -> SchDrawing {
    SchDrawing::Rect {
        uuid: ID,
        start,
        end,
        width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

fn corners(drawing: &SchDrawing) -> (Point, Point) {
    match drawing {
        SchDrawing::Rect { start, end, .. } => (*start, *end),
        other => panic!("not a rectangle: {other:?}"),
    }
}

fn curve(shape: CurveShape) -> SchDrawing {
    SchDrawing::Curve(SchCurve::new(ID, shape, 0.0))
}

fn shape(drawing: &SchDrawing) -> CurveShape {
    match drawing {
        SchDrawing::Curve(c) => c.shape,
        other => panic!("not a curve: {other:?}"),
    }
}

#[test]
fn a_rectangle_corner_drag_keeps_the_opposite_corner() {
    let r = rect(grid(40.0, 40.0), grid(50.0, 46.0));
    let after = drag_and_undo(&r, grid(50.0, 46.0), grid(55.0, 50.0));
    let (start, end) = corners(&after);
    assert_near(start, grid(40.0, 40.0), "the opposite corner stays");
    assert_near(end, grid(55.0, 50.0), "the corner follows");
}

#[test]
fn a_rectangle_edge_drag_moves_that_edge_alone() {
    let r = rect(grid(40.0, 40.0), grid(50.0, 46.0));
    let after = drag_and_undo(&r, grid(45.0, 40.0), grid(47.0, 30.0));
    let (start, end) = corners(&after);
    assert_near(start, grid(40.0, 30.0), "only the top edge moves");
    assert_near(end, grid(50.0, 46.0), "the other edges stay");
}

#[test]
fn a_rectangle_never_shrinks_below_one_grid_step() {
    // Stored from its maximum corner: the corners keep their roles.
    let r = rect(grid(50.0, 46.0), grid(40.0, 40.0));
    let after = drag_and_undo(&r, grid(50.0, 43.0), grid(30.0, 43.0));
    let (start, end) = corners(&after);
    assert_near(start, grid(41.0, 46.0), "one step from the left edge");
    assert_near(end, grid(40.0, 40.0), "the left edge stays");
}

#[test]
fn a_round_rectangle_corner_drag_keeps_its_radius() {
    let rr = curve(CurveShape::round_rect(grid(40.0, 40.0), grid(50.0, 46.0)));
    let after = shape(&drag_and_undo(&rr, grid(40.0, 40.0), grid(35.0, 38.0)));
    let CurveShape::RoundRect {
        from,
        to,
        corner_radius,
    } = after
    else {
        panic!("not a round rectangle: {after:?}");
    };
    assert_near(from, grid(35.0, 38.0), "the corner follows");
    assert_near(to, grid(50.0, 46.0), "the opposite corner stays");
    assert_length(
        corner_radius,
        CurveShape::DEFAULT_CORNER_RADIUS_MM,
        "the radius",
    );
}

fn assert_length(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 1e-6, "{what}: {a} against {b}");
}

#[test]
fn a_round_rectangle_radius_grip_sets_the_corner_radius() {
    let rr = curve(CurveShape::RoundRect {
        from: grid(40.0, 40.0),
        to: grid(50.0, 46.0),
        corner_radius: step(),
    });
    let after = shape(&drag_and_undo(&rr, grid(41.0, 46.0), grid(42.0, 46.0)));
    let CurveShape::RoundRect { corner_radius, .. } = after else {
        panic!("not a round rectangle: {after:?}");
    };
    assert_length(corner_radius, 2.0 * step(), "two steps");
}

#[test]
fn a_circle_radius_drag_lands_on_the_grid_with_the_centre_kept() {
    let c = SchDrawing::Circle {
        uuid: ID,
        center: grid(40.0, 40.0),
        radius: 4.0 * step(),
        width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    // sqrt(7² + 4²) = 8.06 steps: the radius takes 8.
    let after = drag_and_undo(&c, grid(44.0, 40.0), grid(47.0, 44.0));
    let SchDrawing::Circle { center, radius, .. } = after else {
        panic!("not a circle: {after:?}");
    };
    assert_near(center, grid(40.0, 40.0), "the centre stays");
    assert_length(radius, 8.0 * step(), "eight steps");
}

#[test]
fn an_ellipse_axis_drag_sets_that_radius_and_never_zero() {
    let e = curve(CurveShape::Ellipse {
        center: grid(40.0, 40.0),
        radius_x: 6.0 * step(),
        radius_y: 3.0 * step(),
    });
    let after = shape(&drag_and_undo(&e, grid(46.0, 40.0), grid(50.0, 43.0)));
    let CurveShape::Ellipse {
        center,
        radius_x,
        radius_y,
    } = after
    else {
        panic!("not an ellipse: {after:?}");
    };
    assert_near(center, grid(40.0, 40.0), "the centre stays");
    assert_length(radius_x, 10.0 * step(), "the X radius follows");
    assert_length(radius_y, 3.0 * step(), "the Y radius stays");

    let after = shape(&drag_and_undo(&e, grid(40.0, 43.0), grid(41.0, 40.0)));
    let CurveShape::Ellipse { radius_y, .. } = after else {
        panic!("not an ellipse: {after:?}");
    };
    assert_length(radius_y, step(), "one step");
}

fn arc(start: Point, mid: Point, end: Point) -> SchDrawing {
    SchDrawing::Arc {
        uuid: ID,
        start,
        mid,
        end,
        width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

fn arc_points(drawing: &SchDrawing) -> [Point; 3] {
    match drawing {
        SchDrawing::Arc {
            start, mid, end, ..
        } => [*start, *mid, *end],
        other => panic!("not an arc: {other:?}"),
    }
}

#[test]
fn an_arc_start_drag_turns_the_start_with_the_centre_and_end_kept() {
    let a = arc(grid(44.0, 40.0), grid(40.0, 44.0), grid(36.0, 40.0));
    let [start, mid, end] = arc_points(&drag_and_undo(&a, grid(44.0, 40.0), grid(40.0, 36.0)));
    assert_near(start, grid(40.0, 36.0), "the start follows");
    assert_near(end, grid(36.0, 40.0), "the end stays");
    // The same way round, 270 degrees from 270 to 180: halfway is at 45.
    let r = 4.0 * step();
    let half = std::f64::consts::FRAC_PI_4;
    let c = grid(40.0, 40.0);
    let expected_mid = Point::new(c.x + r * half.cos(), c.y + r * half.sin());
    assert_near(mid, expected_mid, "the mid point is halfway");
}

#[test]
fn a_turned_arc_radius_drag_keeps_its_centre_and_angles() {
    let a = arc(grid(44.0, 40.0), grid(40.0, 44.0), grid(36.0, 40.0));
    let mut app = app_with_selected(a);
    let _ = app.update(Message::Edit(EditMsg::RotateSelectedCounterclockwise));
    let turned = placed(&app);
    let [s, m, e] = arc_points(&turned);
    let (cx, cy, r) = circumcircle(s, m, e).expect("an arc");
    let (ux, uy) = ((m.x - cx) / r, (m.y - cy) / r);
    let to = Point::new(cx + ux * (r + 2.0 * step()), cy + uy * (r + 2.0 * step()));
    assert_dropped(drag(&mut app, m, to));
    let after = arc_points(&placed(&app));
    let k = (r + 2.0 * step()) / r;
    for (now, was) in after.iter().zip([s, m, e]) {
        let expected = Point::new(cx + (was.x - cx) * k, cy + (was.y - cy) * k);
        assert_near(*now, expected, "each point moves out along its ray");
    }
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(placed(&app), turned, "one undo puts the arc back");
}

fn polygon() -> SchDrawing {
    SchDrawing::Polyline {
        uuid: ID,
        points: vec![grid(40.0, 40.0), grid(50.0, 40.0), grid(45.0, 48.0)],
        width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    }
}

#[test]
fn a_polygon_vertex_drag_moves_that_vertex_alone() {
    let p = polygon();
    let after = drag_and_undo(&p, grid(45.0, 48.0), grid(45.0, 52.0));
    let SchDrawing::Polyline { points, .. } = after else {
        panic!("not a polygon: {after:?}");
    };
    assert_eq!(points.len(), 3, "no vertex added or lost");
    assert_near(points[0], grid(40.0, 40.0), "vertex 0 stays");
    assert_near(points[1], grid(50.0, 40.0), "vertex 1 stays");
    assert_near(points[2], grid(45.0, 52.0), "vertex 2 follows");
}

#[test]
fn a_polygon_vertex_dropped_on_its_neighbour_changes_nothing() {
    let p = polygon();
    let mut app = app_with_selected(p.clone());
    let message = drag(&mut app, grid(45.0, 48.0), grid(40.0, 40.0));
    assert!(message.is_none(), "nothing to commit: {message:?}");
    assert_eq!(placed(&app), p, "the polygon is as it was");
}
