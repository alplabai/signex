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

/// A simple ring that does not cross itself is cut as before.
#[test]
fn a_ring_that_does_not_cross_itself_keeps_its_ear_clipping() {
    let l = [p(0, 0), p(10, 0), p(10, 4), p(4, 4), p(4, 10), p(0, 10)];
    assert!(!crosses_itself(&l));
    assert!(crosses_itself(&bowtie()));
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
