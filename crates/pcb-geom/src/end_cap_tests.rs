//! #2575: a Square or Flat track, arc or board line is measured by the
//! shape it is drawn and manufactured with.

use signex_types::pcb::{Point, Segment, TrackAttributes};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_end_cap::EndCap;
use uuid::Uuid;

use super::*;
use crate::{arc_shapes, track_shape};

fn track(cap: EndCap) -> Segment {
    Segment {
        uuid: Uuid::from_u128(1),
        start: Point::new(0.0, 0.0),
        end: Point::new(2.0, 0.0),
        width: 0.4,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        attributes: TrackAttributes {
            end_cap: cap,
            ..TrackAttributes::default()
        },
        unknown_columns: Default::default(),
    }
}

fn nm(x_mm: f64, y_mm: f64) -> PointNm {
    PointNm::from_mm(Point::new(x_mm, y_mm), "test").unwrap()
}

#[test]
fn a_round_track_is_still_its_capsule() {
    assert_eq!(
        track_shape(&track(EndCap::Round)).unwrap(),
        Shape::Capsule {
            a: nm(0.0, 0.0),
            b: nm(2.0, 0.0),
            radius: 200_000,
        }
    );
}

#[test]
fn a_square_track_reaches_its_corners_and_a_flat_one_stops_at_its_end() {
    let square = track_shape(&track(EndCap::Square)).unwrap();
    assert_eq!(
        square,
        Shape::Rect {
            center: nm(1.0, 0.0),
            half_w: 1_200_000,
            half_h: 200_000,
            rotation_deg: 0.0,
        }
    );
    let corner = nm(2.15, 0.15);
    assert!(square.contains(corner, 0), "a square end covers its corner");
    let round = track_shape(&track(EndCap::Round)).unwrap();
    assert!(!round.contains(corner, 0), "a round end does not");
    let flat = track_shape(&track(EndCap::Flat)).unwrap();
    assert!(!flat.contains(nm(2.1, 0.0), 0), "nothing past a flat end");
    assert!(flat.contains(nm(1.9, 0.19), 0));
}

/// The clearance to copper off the end of a track follows its cap: a pad
/// 0.5 mm past the corner of a square end is nearer than to a round one.
#[test]
fn the_gap_past_a_track_end_follows_its_cap() {
    let pad = Shape::Disc {
        center: nm(2.5, 0.5),
        radius: 100_000,
    };
    let gap = |cap| {
        track_shape(&track(cap))
            .unwrap()
            .separation(&pad)
            .distance_nm()
    };
    let (round, square, flat) = (gap(EndCap::Round), gap(EndCap::Square), gap(EndCap::Flat));
    assert!(square < round, "{square} < {round}");
    assert!(round < flat, "{round} < {flat}");
}

#[test]
fn an_upright_track_turns_by_a_whole_quarter() {
    let mut upright = track(EndCap::Flat);
    upright.end = Point::new(0.0, 3.0);
    let Shape::Rect { rotation_deg, .. } = track_shape(&upright).unwrap() else {
        panic!("a flat track is a rectangle");
    };
    assert_eq!(rotation_deg, 90.0);
}

#[test]
fn a_flat_arc_is_square_pieces_with_round_dots_between() {
    let arc = TrackArc {
        uuid: Uuid::from_u128(2),
        start: Point::new(0.0, 0.0),
        mid: Point::new(5.0, 5.0),
        end: Point::new(10.0, 0.0),
        width: 0.3,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        end_cap: EndCap::Flat,
    };
    let shapes = arc_shapes(&arc).unwrap();
    let round = TrackArc {
        end_cap: EndCap::Round,
        ..arc.clone()
    };
    let chords = arc_shapes(&round).unwrap().len();
    assert!(chords > 1);
    assert_eq!(
        shapes.len(),
        2 * chords - 1,
        "a piece per chord, a dot per bend"
    );
    let rects = shapes
        .iter()
        .filter(|s| matches!(s, Shape::Rect { .. }))
        .count();
    assert_eq!(rects, chords);
    assert!(
        shapes
            .iter()
            .filter(|s| matches!(s, Shape::Capsule { .. }))
            .all(|s| matches!(s, Shape::Capsule { a, b, .. } if a == b)),
        "every round piece is a dot"
    );
}
