//! The timing diagram's box (#3522): scaled and turned from the stored size,
//! turned about its centre, and a lane binding that goes stale instead of
//! moving.

use uuid::Uuid;

use super::{LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet};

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
    assert!(
        close(d.position, Point::new(12.54, 18.73)),
        "{:?}",
        d.position
    );
}

/// The name, else the head text, else "Timing diagram N"; blank counts as
/// none (decided 2026-12-05).
#[test]
fn the_display_name_falls_back_to_the_head_text_then_the_number() {
    let mut d = diagram();
    assert_eq!(d.display_name(0, None), "Timing diagram 1");
    assert_eq!(d.display_name(2, Some("  ")), "Timing diagram 3");
    assert_eq!(d.display_name(2, Some(" SPI read ")), "SPI read");
    d.name = " \t".to_string();
    assert_eq!(d.display_name(0, Some("SPI read")), "SPI read");
    d.name = "spi-read".to_string();
    assert_eq!(d.display_name(4, Some("SPI read")), "spi-read");
}

/// Diagrams are numbered in drawing order, other drawings skipped.
#[test]
fn a_sheet_lists_its_diagrams_in_drawing_order() {
    let mut sheet = SchematicSheet::default();
    let mut second = diagram();
    second.uuid = Uuid::from_u128(2);
    sheet.drawings.push(SchDrawing::TimingDiagram(diagram()));
    sheet.drawings.push(SchDrawing::Line {
        uuid: Uuid::from_u128(9),
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 0.0),
        width: 0.0,
        stroke_color: None,
        locked: false,
    });
    sheet.drawings.push(SchDrawing::TimingDiagram(second));
    let ids: Vec<Uuid> = sheet.timing_diagrams().map(|t| t.uuid).collect();
    assert_eq!(ids, vec![Uuid::from_u128(1), Uuid::from_u128(2)]);
}

/// Q-S4: a binding keeps the lane index and the name at bind time, so a
/// renamed lane shows it stale and "keep for <new name>" re-records the name
/// at the same index.
#[test]
fn a_stale_binding_is_kept_for_the_new_name_in_place() {
    let mut binding = LaneBinding {
        lane: 1,
        lane_name: "dat".to_string(),
        net: "DATA0".to_string(),
        unknown: Default::default(),
    };
    assert!(!binding.is_current(Some("mosi")));
    binding.lane_name = "mosi".to_string();
    assert!(binding.is_current(Some("mosi")));
    assert_eq!((binding.lane, binding.net.as_str()), (1, "DATA0"));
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
