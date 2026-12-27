//! #3946: the box test in `NetCopper::touches` never leaves out copper that
//! touches an island, even when it meets the island at one point on the
//! island's box edge. #4322: the island-area limit measures inside an
//! island's outline.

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

/// A square of `side` mm at `x` mm, with a square hole of `hole` mm in its
/// middle when `hole` is above 0.
fn square_mm(x: i64, side: i64, hole: i64) -> Polygon {
    const MM: i64 = 1_000_000;
    let p = PointNm::new;
    let ring =
        |x0: i64, y0: i64, s: i64| vec![p(x0, y0), p(x0 + s, y0), p(x0 + s, y0 + s), p(x0, y0 + s)];
    let inset = (side - hole) * MM / 2;
    let holes = if hole > 0 {
        vec![ring(x * MM + inset, inset, hole * MM)]
    } else {
        Vec::new()
    };
    Polygon::new(ring(x * MM, 0, side * MM), holes)
}

/// #4322: the island-area limit measures inside an island's outline, its
/// holes not subtracted. A 10 mm square with a 9 mm hole (100 mm² inside
/// its outline, 19 mm² of copper) is kept under a 50 mm² limit; a solid
/// 5 mm square (25 mm²) is still removed, a solid 8 mm one (64 mm²) kept.
#[test]
fn the_island_limit_measures_inside_the_outline() {
    let mut zone = crate::tool_fixture::zone(1, 1, "pour", (0.0, 0.0, 100.0, 20.0));
    zone.min_island_area = 50.0;
    let board = crate::tool_fixture::empty_board();
    let holed = square_mm(0, 10, 9);
    assert_eq!(holed.twice_outer_area(), 2 * 100 * 1_000_000_000_000);
    assert_eq!(holed.twice_area(), 2 * 19 * 1_000_000_000_000);
    let pieces = vec![holed.clone(), square_mm(20, 5, 0), square_mm(40, 8, 0)];
    let (kept, dropped) = drop_islands(&board, &zone, u32::MAX, pieces);
    assert_eq!(kept, [holed, square_mm(40, 8, 0)]);
    assert_eq!(dropped, [square_mm(20, 5, 0)]);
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
