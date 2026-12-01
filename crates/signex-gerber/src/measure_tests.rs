use pcb_geom::{PointNm, Shape};

use super::{Reading, SnapKind, edge_gap};
use crate::image::{Object, ObjectAttributes, ObjectKind, Polarity};
use crate::source::SourceLine;

const MM: i64 = 1_000_000;

fn p(x: i64, y: i64) -> PointNm {
    PointNm::new(x, y)
}

fn object(kind: ObjectKind, shapes: Vec<Shape>) -> Object {
    Object {
        kind,
        polarity: Polarity::Dark,
        aperture: Some(10),
        attributes: ObjectAttributes::default(),
        at: SourceLine {
            file: "t.gbr".to_string(),
            line: 1,
        },
        shapes,
    }
}

/// A round pad of radius 0.5 mm centred at `(x_mm, y_mm)`.
fn pad(x_mm: i64, y_mm: i64) -> Object {
    let at = p(x_mm * MM, y_mm * MM);
    object(
        ObjectKind::Flash { at },
        vec![Shape::Disc {
            center: at,
            radius: MM / 2,
        }],
    )
}

fn track(from: PointNm, to: PointNm) -> Object {
    object(
        ObjectKind::Line { from, to },
        vec![Shape::Capsule {
            a: from,
            b: to,
            radius: MM / 10,
        }],
    )
}

#[test]
fn a_reading_has_legs_distance_and_angle() {
    let reading = Reading {
        from: p(0, 0),
        to: p(3 * MM, 4 * MM),
    };
    assert_eq!((reading.dx(), reading.dy()), (3 * MM, 4 * MM));
    assert!((reading.distance() - 5.0 * MM as f64).abs() < 1.0);
    let angle = reading.angle_deg();
    assert!((angle - 53.130_102).abs() < 1e-4, "{angle}");
}

#[test]
fn the_angle_runs_counter_clockwise_through_360() {
    let down = Reading {
        from: p(0, 0),
        to: p(0, -MM),
    };
    assert!((down.angle_deg() - 270.0).abs() < 1e-9);
    let right = Reading {
        from: p(MM, MM),
        to: p(2 * MM, MM),
    };
    assert_eq!(right.angle_deg(), 0.0);
}

#[test]
fn a_pad_snaps_to_its_centre_before_its_edge() {
    let snap = pad(2, 3)
        .snap(p(2 * MM + 100_000, 3 * MM), 200_000)
        .unwrap();
    assert_eq!((snap.at, snap.kind), (p(2 * MM, 3 * MM), SnapKind::Centre));
}

#[test]
fn a_pad_snaps_to_its_edge_when_the_centre_is_out_of_reach() {
    let snap = pad(0, 0).snap(p(600_000, 0), 150_000).unwrap();
    assert_eq!(snap.kind, SnapKind::Edge);
    // The edge is walked as a polygon, so the point is within a hair of 0.5 mm.
    assert!((495_000..=500_000).contains(&snap.at.x), "{:?}", snap.at);
}

#[test]
fn a_track_snaps_to_its_corner_and_nothing_far_away() {
    let line = track(p(0, 0), p(10 * MM, 0));
    let snap = line.snap(p(10 * MM + 20_000, 30_000), 100_000).unwrap();
    assert_eq!((snap.at, snap.kind), (p(10 * MM, 0), SnapKind::Corner));
    assert!(line.snap(p(5 * MM, 5 * MM), 100_000).is_none());
}

#[test]
fn a_slot_has_its_middle_as_centre() {
    let slot = object(
        ObjectKind::Hole {
            at: p(0, 0),
            diameter: Some(MM),
            tool: 1,
            slot_to: Some(p(4 * MM, 0)),
        },
        Vec::new(),
    );
    assert_eq!(slot.centre(), Some(p(2 * MM, 0)));
    assert!(track(p(0, 0), p(MM, 0)).centre().is_none());
}

#[test]
fn the_gap_of_two_pads_is_edge_to_edge() {
    let gap = edge_gap(&pad(0, 0), &pad(2, 0)).unwrap();
    assert_eq!(gap.nm, MM);
    assert_eq!((gap.from, gap.to), (p(MM / 2, 0), p(3 * MM / 2, 0)));
}

#[test]
fn touching_objects_have_no_gap() {
    assert_eq!(edge_gap(&pad(0, 0), &pad(1, 0)).unwrap().nm, 0);
}

#[test]
fn an_object_with_no_shape_has_no_gap() {
    let marker = object(ObjectKind::Flash { at: p(0, 0) }, Vec::new());
    assert!(edge_gap(&marker, &pad(2, 0)).is_none());
}
