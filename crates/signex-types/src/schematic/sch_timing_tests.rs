//! The timing diagram's box (#3522): scaled and turned from the stored size,
//! turned about its centre, and a lane binding that goes stale instead of
//! moving.

use uuid::Uuid;

use super::{LaneBinding, Point, SchTimingDiagram};

fn diagram() -> SchTimingDiagram {
    SchTimingDiagram::new(
        Uuid::from_u128(1),
        Point::new(10.0, 20.0),
        "{ signal: [] }".to_string(),
        [40.0, 10.0],
    )
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

#[test]
fn the_box_is_the_stored_size_scaled_and_turned() {
    let mut d = diagram();
    assert_eq!(d.drawn_size(), (40.0, 10.0));
    d.scale_percent = 50;
    assert_eq!(d.drawn_size(), (20.0, 5.0));
    d.rotation = 1;
    assert_eq!(d.drawn_size(), (5.0, 20.0));
    assert_eq!(d.bounds(), (Point::new(10.0, 20.0), Point::new(15.0, 40.0)));
    d.size_mm = [f64::NAN, -3.0];
    assert_eq!(d.drawn_size(), (0.0, 0.0));
}

/// A quarter turn keeps the centre where `f` puts it and swaps the sides;
/// four turns are none.
#[test]
fn a_turn_keeps_the_centre_and_swaps_the_sides() {
    let mut d = diagram();
    let centre = d.centre();
    d.turn(1, |p| p);
    assert_eq!(d.rotation, 1);
    assert!(close(d.centre(), centre), "{:?}", d.centre());
    assert_eq!(d.drawn_size(), (10.0, 40.0));
    d.turn(3, |p| p);
    assert_eq!(d.rotation, 0);
    assert_eq!(d, diagram());
}

#[test]
fn a_move_keeps_the_turn() {
    let mut d = diagram();
    d.rotation = 2;
    d.map_points(|p| Point::new(p.x + 2.54, p.y - 1.27));
    assert_eq!(d.rotation, 2);
    assert!(close(d.position, Point::new(12.54, 18.73)), "{:?}", d.position);
}

#[test]
fn a_binding_is_current_only_while_its_lane_keeps_the_name() {
    let binding = LaneBinding {
        lane: 2,
        lane_name: "dat".to_string(),
        net: "DATA0".to_string(),
        unknown: Default::default(),
    };
    assert!(binding.is_current(Some("dat")));
    assert!(!binding.is_current(Some("clk")));
    assert!(!binding.is_current(None));
}
