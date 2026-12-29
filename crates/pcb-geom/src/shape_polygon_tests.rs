//! The polygon pad's ring and convex pieces (#2242).

use super::*;

fn p(x: i64, y: i64) -> PointNm {
    PointNm::new(x, y)
}

fn twice_area(ring: &[PointNm]) -> i128 {
    (0..ring.len())
        .map(|i| ring[i].cross(ring[(i + 1) % ring.len()]))
        .sum()
}

#[test]
fn a_clockwise_ring_is_turned_counter_clockwise() {
    let clockwise = vec![p(0, 0), p(0, 10), p(10, 10), p(10, 0)];
    let ring = ccw_ring(clockwise);
    assert!(twice_area(&ring) > 0);
    assert_eq!(ring.len(), 4);
}

#[test]
fn a_convex_ring_is_one_piece_without_its_straight_corners() {
    let square = [p(0, 0), p(5, 0), p(10, 0), p(10, 10), p(0, 10)];
    assert_eq!(
        convex_pieces(&square),
        vec![vec![p(0, 0), p(10, 0), p(10, 10), p(0, 10)]]
    );
}

#[test]
fn a_concave_ring_is_triangles_that_cover_its_area_exactly() {
    let l = [p(0, 0), p(10, 0), p(10, 4), p(4, 4), p(4, 10), p(0, 10)];
    let pieces = convex_pieces(&l);
    assert_eq!(pieces.len(), 4);
    let covered: i128 = pieces.iter().map(|t| twice_area(t)).sum();
    assert_eq!(covered, twice_area(&l));
    assert!(pieces.iter().all(|t| twice_area(t) > 0));
}

/// A 4-corner bowtie: its diagonals cross at (5, 5), and it encloses only
/// the two lobes at its left and right sides (#4404).
fn bowtie() -> [PointNm; 4] {
    [p(0, 0), p(10, 10), p(10, 0), p(0, 10)]
}

#[test]
fn a_bowtie_is_cut_into_its_two_lobes_only() {
    let pieces = convex_pieces(&bowtie());
    let covered: i128 = pieces.iter().map(|t| twice_area(t)).sum();
    // Each lobe is a triangle of base 10 and height 5: twice its area is 50.
    assert_eq!(covered, 100, "{pieces:?}");
    assert!(pieces.iter().all(|t| twice_area(t) > 0), "{pieces:?}");
}

#[test]
fn a_pad_between_a_bowties_lobes_is_not_touched() {
    use crate::shape::Shape;
    let mm = 1_000_000;
    let ring: Vec<PointNm> = (bowtie().iter())
        .map(|c| PointNm::new(c.x * mm, c.y * mm))
        .collect();
    let pour = Shape::Polygon {
        ring: ring.into(),
        radius: 0,
    };
    let disc = |x: i64, y: i64| Shape::Disc {
        center: PointNm::new(x * mm, y * mm),
        radius: mm / 2,
    };
    // Above and below the crossing, between both diagonals: no copper.
    assert!(!pour.overlaps(&disc(5, 9)), "above the crossing");
    assert!(!pour.overlaps(&disc(5, 1)), "below the crossing");
    // In each lobe: copper.
    assert!(pour.overlaps(&disc(1, 5)), "left lobe");
    assert!(pour.overlaps(&disc(9, 5)), "right lobe");
}

/// A crossing ring with a corner on its own edge: the repeated corner must
/// not stop ear clipping and hide most of the copper (review of #4407).
#[test]
fn a_crossing_ring_with_a_corner_on_its_own_edge_keeps_its_copper() {
    let mm = 1_000_000;
    // Corner (3, 0) lies on the edge (0, 0)-(6, 0), and the ring crosses itself.
    let ring = [(4, 4), (4, 2), (3, 0), (6, 8), (0, 0), (6, 0)]
        .map(|(x, y)| p(x * mm, y * mm))
        .to_vec();
    let copper = crate::shape::Shape::Polygon {
        ring: ccw_ring(ring),
        radius: 0,
    };
    // Inside the enclosed area, clear of every edge.
    let pad = crate::shape::Shape::Disc {
        center: p(4_500_000, 900_000),
        radius: 500_000,
    };
    assert!(copper.overlaps(&pad), "a pad inside the copper is missed");
}

#[test]
fn only_a_ring_whose_edges_meet_crosses_itself() {
    let l = [p(0, 0), p(10, 0), p(10, 4), p(4, 4), p(4, 10), p(0, 10)];
    assert!(!crosses_itself(&l));
    assert!(crosses_itself(&bowtie()));
}

/// A pentagram drawn in one stroke: every corner turns left, so it reads as
/// convex corner by corner, but it winds round twice. It must be measured
/// by the star it encloses, not its hull.
#[test]
fn a_pentagram_is_measured_by_its_star_not_its_hull() {
    let star = [
        p(0, 1000),
        p(-588, -809),
        p(951, 309),
        p(-951, 309),
        p(588, -809),
    ];
    assert!(is_convex(&star), "every corner turns left");
    assert!(!turns_once_left(&star));
    let square = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
    assert!(turns_once_left(&square));
    let pieces = convex_pieces(&star);
    assert!(pieces.iter().all(|t| twice_area(t) > 0), "{pieces:?}");
    let in_any = |q: PointNm| pieces.iter().any(|t| inside_convex(t, q));
    assert!(in_any(p(0, 0)), "the middle: {pieces:?}");
    assert!(in_any(p(0, 900)), "a tip: {pieces:?}");
    // Between two tips, inside the hull but outside the star.
    assert!(!in_any(p(353, 485)), "a notch: {pieces:?}");
}

#[test]
fn a_ring_with_no_area_has_no_pieces() {
    assert!(convex_pieces(&[p(0, 0), p(5, 0), p(10, 0)]).is_empty());
    assert!(convex_pieces(&[]).is_empty());
}

#[test]
fn a_grown_ring_covers_the_polygon_by_at_least_the_radius() {
    let square = [p(0, 0), p(100, 0), p(100, 100), p(0, 100)];
    let grown = polygon_covering_ring(&square, 20);
    let bounds = crate::rect::RectNm::bounding(grown.iter().copied()).unwrap();
    assert!(bounds.min.x <= -20 && bounds.max.x >= 120, "{bounds:?}");
    assert_eq!(polygon_covering_ring(&square, 0), square.to_vec());
}

#[test]
fn a_ring_bridged_to_its_window_is_cut_round_the_window() {
    // A 60 x 60 square with a 20 x 20 window, one ring joined by a bridge.
    let keyhole = [
        p(-30, -30),
        p(30, -30),
        p(30, 30),
        p(-30, 30),
        p(-30, -30),
        p(-10, -10),
        p(-10, 10),
        p(10, 10),
        p(10, -10),
        p(-10, -10),
    ];
    let pieces = convex_pieces(&ccw_ring(keyhole.to_vec()));
    let covered: i128 = pieces.iter().map(|t| twice_area(t)).sum();
    assert_eq!(covered, 2 * (60 * 60 - 20 * 20), "{pieces:?}");
    assert!(pieces.iter().all(|t| twice_area(t) > 0));
    let in_any = |q: PointNm| pieces.iter().any(|t| inside_convex(t, q));
    assert!(!in_any(p(0, 0)), "the window stays open: {pieces:?}");
    assert!(in_any(p(20, 0)) && in_any(p(-20, 25)));
}
