//! #3946: the box test in `NetCopper::touches` never leaves out copper that
//! touches an island, even when it meets the island at one point on the
//! island's box edge.

use super::*;
use crate::units::PointNm;

/// A 1000 nm square island at the origin.
fn island() -> Polygon {
    let p = PointNm::new;
    Polygon::new(
        vec![p(0, 0), p(1000, 0), p(1000, 1000), p(0, 1000)],
        Vec::new(),
    )
}

/// Whether net copper of `shapes` and `areas` touches the island, with the
/// box test, and as the exact tests alone say.
fn touches(shapes: Vec<Shape>, areas: Vec<Polygon>) -> (bool, bool) {
    let piece = island();
    let exact = shapes.iter().any(|s| shape_meets_area(s, &piece))
        || areas.iter().any(|a| areas_meet(a, &piece));
    (NetCopper { shapes, areas }.touches(&piece), exact)
}

#[test]
fn copper_meeting_an_island_at_one_point_on_its_box_edge_keeps_it() {
    let p = PointNm::new;
    let cases = [
        (
            "a rect turned 90°, corner on the island's corner",
            Shape::Rect {
                center: p(1100, 1150),
                half_w: 150,
                half_h: 100,
                rotation_deg: 90.0,
            },
        ),
        (
            "a disc on the island's right edge",
            Shape::Disc {
                center: p(1500, 500),
                radius: 500,
            },
        ),
        (
            "a capsule ending on the island's corner",
            Shape::Capsule {
                a: p(1100, 1000),
                b: p(1400, 1400),
                radius: 100,
            },
        ),
    ];
    for (what, shape) in cases {
        let (pruned, exact) = touches(vec![shape], Vec::new());
        assert!(exact, "{what}: the exact test counts it");
        assert_eq!(pruned, exact, "{what}");
    }
    let corner = Polygon::new(
        vec![p(1000, 1000), p(2000, 1000), p(2000, 2000), p(1000, 2000)],
        Vec::new(),
    );
    let (pruned, exact) = touches(Vec::new(), vec![corner]);
    assert!(
        exact,
        "an area on the island's corner: the exact test counts it"
    );
    assert_eq!(pruned, exact, "an area on the island's corner");
}

#[test]
fn copper_off_the_island_box_does_not_keep_it() {
    let p = PointNm::new;
    let far = Shape::Disc {
        center: p(5000, 5000),
        radius: 100,
    };
    assert_eq!(touches(vec![far], Vec::new()), (false, false));
}
