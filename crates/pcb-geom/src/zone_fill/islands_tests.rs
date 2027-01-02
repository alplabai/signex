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
    let kept = drop_islands(&board, &zone, u32::MAX, pieces, &Reliefs::default());
    assert_eq!(kept.pieces, [holed, square_mm(40, 8, 0)]);
    assert_eq!(kept.islands, [square_mm(20, 5, 0)]);
    assert!(kept.joined.is_empty(), "no piece was trimmed");
}

/// A rectangle from `(x0, y0)` to `(x1, y1)` in tenths of a mm.
fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Polygon {
    const TENTH: i64 = 100_000;
    let p = |x: i64, y: i64| PointNm::new(x * TENTH, y * TENTH);
    Polygon::new(vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)], Vec::new())
}

/// The relief of a pad at the origin: a gap out to 1 mm and two spokes
/// 0.2 mm wide, east and west, 3 mm long.
fn relief() -> Reliefs {
    Reliefs {
        clear: vec![rect(-10, -10, 10, 10)],
        spokes: vec![rect(0, -1, 30, 1), rect(-30, -1, 0, 1)],
    }
}

/// `pieces` with `spokes` joined, as the fill joins them.
fn joined_by(pieces: Vec<Polygon>, spokes: &[Polygon]) -> Vec<Polygon> {
    super::super::relief::joined(pieces, spokes)
}

/// A pour of net 1 dropping islands under `min` mm2, its dead copper too
/// when `dead`, on a board with a 1 mm pad of net 1 at the origin.
fn rules(min: f64, dead: bool) -> (PcbBoard, Zone) {
    let mut zone = crate::tool_fixture::zone(1, 1, "pour", (-50.0, -50.0, 50.0, 50.0));
    zone.min_island_area = min;
    zone.remove_dead_islands = dead;
    let mut board = crate::tool_fixture::empty_board();
    let pad = crate::tool_fixture::pad_part(10, (0.0, 0.0), 1.0, 1);
    board.footprints.push(pad);
    (board, zone)
}

fn holds(pieces: &[Polygon], x_tenths: i64) -> bool {
    let at = PointNm::new(x_tenths * 100_000, 0);
    pieces.iter().any(|piece| piece.contains_point(at))
}

/// #4558: a small island a spoke cross joins to a large piece is measured
/// as it was before the spokes, so it goes, and the spoke into it with it;
/// the large piece keeps its own spoke.
#[test]
fn a_small_island_a_spoke_cross_joins_to_a_large_piece_is_dropped() {
    let (board, zone) = rules(10.0, false);
    let small = rect(-40, -10, -10, 10);
    let large = rect(10, -50, 200, 50);
    let copper = joined_by(vec![small.clone(), large], &relief().spokes);
    assert_eq!(copper.len(), 1, "the spokes join the two");

    let kept = drop_islands(&board, &zone, u32::MAX, copper.clone(), &relief());

    assert_eq!(kept.pieces.len(), 1);
    assert!(holds(&kept.pieces, 50), "the large piece stays");
    assert!(holds(&kept.pieces, 5), "with the spoke into it");
    assert!(
        !holds(&kept.pieces, -5),
        "the spoke into the small island goes"
    );
    assert!(!holds(&kept.pieces, -25), "the small island goes");
    assert_eq!(kept.islands.len(), 1);
    assert_eq!(kept.islands[0].twice_outer_area(), small.twice_outer_area());
    assert_eq!(
        kept.joined, copper,
        "a refill starts from the joined copper"
    );
}

/// #4558: a large island whose only contact with the net is a spoke is
/// kept: the dead-copper rule reads the copper with its spokes.
#[test]
fn a_large_island_reached_only_by_spokes_is_kept() {
    let (board, zone) = rules(10.0, true);
    let large = rect(10, -50, 200, 50);
    let spokes = [rect(0, -1, 30, 1)];
    let copper = joined_by(vec![large.clone()], &spokes);
    let reliefs = Reliefs {
        clear: relief().clear,
        spokes: spokes.to_vec(),
    };

    let kept = drop_islands(&board, &zone, u32::MAX, copper.clone(), &reliefs);
    assert_eq!(kept.pieces, copper);
    assert!(kept.islands.is_empty() && kept.joined.is_empty());

    let alone = drop_islands(&board, &zone, u32::MAX, vec![large], &reliefs);
    assert!(alone.pieces.is_empty(), "without its spoke it is dead");
}

/// #4558: an island at least the least area only once its spokes count is
/// dropped: 6 mm2 of copper and 0.8 mm2 of spokes under a 6.5 mm2 limit.
#[test]
fn an_island_big_enough_only_with_its_spokes_is_dropped() {
    let (board, zone) = rules(6.5, false);
    let small = rect(-40, -10, -10, 10);
    let copper = joined_by(vec![small], &relief().spokes);
    assert_eq!(copper.len(), 1);
    let min_twice = (6.5 * TWICE_NM2_PER_MM2) as i128;
    assert!(copper[0].twice_outer_area() >= min_twice, "with its spokes");

    let kept = drop_islands(&board, &zone, u32::MAX, copper.clone(), &relief());

    assert!(kept.pieces.is_empty());
    assert_eq!(kept.islands, copper, "dropped whole");
    assert!(kept.joined.is_empty(), "no piece was trimmed");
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
