//! #4139: rings with some edges replaced are the rings a boolean operation
//! gives in full, and edges that do not close or do not decide give none.

use std::slice::from_ref;

use super::*;
use crate::region::difference;

const MM: i64 = 1_000_000;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Polygon {
    let p = |x: i64, y: i64| PointNm::new(x * MM, y * MM);
    Polygon::new(vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)], Vec::new())
}

/// The edges to replace in the fill `was` for the fill `is`.
fn change(was: &[Polygon], is: &[Polygon]) -> (HashSet<Edge>, HashSet<Edge>) {
    let set = |pieces: &[Polygon]| pieces.iter().flat_map(edges).collect::<HashSet<Edge>>();
    let (was, is) = (set(was), set(is));
    (&was - &is, &is - &was)
}

/// A 20 mm plane cut by `cuts`, in the one order.
fn plane(cuts: &[Polygon]) -> Vec<Polygon> {
    ordered(difference(&[rect(0, 0, 20, 20)], cuts))
}

/// Replacing the edges of the plane cut by `was` gives the plane cut by
/// `is`, and the other way round.
fn both_ways(was: &[Polygon], is: &[Polygon]) {
    let (was, is) = (plane(was), plane(is));
    for (from, to) in [(&was, &is), (&is, &was)] {
        let (removed, added) = change(from, to);
        let copper: Vec<&Polygon> = from.iter().collect();
        assert_eq!(spliced(&copper, &removed, &added).as_ref(), Some(to));
    }
}

#[test]
fn a_hole_comes_moves_and_goes() {
    let far = rect(15, 15, 16, 16);
    both_ways(from_ref(&far), &[far.clone(), rect(2, 2, 4, 4)]);
    both_ways(&[far.clone(), rect(2, 2, 4, 4)], &[far, rect(3, 3, 5, 5)]);
}

#[test]
fn a_hole_grows_into_another() {
    let pad = rect(5, 5, 7, 8);
    both_ways(from_ref(&pad), &[pad.clone(), rect(6, 6, 12, 7)]);
}

/// A track across the plane parts it: each hole goes with its half.
#[test]
fn a_cut_across_a_plane_gives_each_hole_to_its_half() {
    let holes = [rect(3, 3, 4, 4), rect(15, 3, 16, 4), rect(3, 15, 4, 16)];
    let mut across = holes.to_vec();
    across.push(rect(9, -1, 10, 21));
    both_ways(&holes, &across);
}

/// Four tracks round a pad close an island with a hole of its own.
#[test]
fn a_ring_of_cuts_leaves_an_island_with_its_hole() {
    let pad = rect(9, 9, 11, 11);
    let mut closed = vec![pad.clone()];
    closed.extend([
        rect(5, 5, 15, 6),
        rect(5, 14, 15, 15),
        rect(5, 5, 6, 15),
        rect(14, 5, 15, 15),
    ]);
    both_ways(&closed[..4], &closed);
    both_ways(&[pad], &closed);
}

#[test]
fn edges_that_do_not_fit_the_copper_give_nothing() {
    let copper = plane(&[rect(2, 2, 4, 4)]);
    let pieces: Vec<&Polygon> = copper.iter().collect();
    let elsewhere = plane(&[rect(8, 8, 9, 9)]);
    let (removed, added) = change(&elsewhere, &plane(&[]));
    assert!(
        spliced(&pieces, &removed, &added).is_none(),
        "removes edges the copper does not have"
    );
    let open: HashSet<Edge> = edges(&rect(8, 8, 9, 9)).take(3).collect();
    assert!(
        spliced(&pieces, &HashSet::new(), &open).is_none(),
        "adds a ring that does not close"
    );
}
