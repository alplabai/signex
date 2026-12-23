//! Whether the edges of two rings share a point (#4137), without trying
//! every edge of one against every edge of the other: the edges are swept
//! in x, and only pairs whose bounds meet get the exact test.
//!
//! Two segments that share a point have bounds that share it, so the sweep
//! drops no crossing as long as every comparison counts equal as meeting.

use crate::rect::RectNm;
use crate::shape::segments_intersect;
use crate::units::PointNm;

/// One edge of a ring and its bounds.
struct RingEdge {
    a: PointNm,
    b: PointNm,
    bounds: RectNm,
}

/// Whether an edge of the closed ring `a` shares a point with an edge of
/// the closed ring `b`; touching counts. Integer nm.
pub(crate) fn rings_cross(a: &[PointNm], b: &[PointNm]) -> bool {
    let bounds = |ring: &[PointNm]| RectNm::bounding(ring.iter().copied());
    let (Some(a_bounds), Some(b_bounds)) = (bounds(a), bounds(b)) else {
        return false;
    };
    let (a, b) = (edges_in(a, &b_bounds), edges_in(b, &a_bounds));
    let (mut i, mut j) = (0, 0);
    // The edge that starts first meets every later one of the other ring
    // that starts before it ends, so each pair is looked at once.
    while i < a.len() && j < b.len() {
        let met = if a[i].bounds.min.x <= b[j].bounds.min.x {
            i += 1;
            meets_any(&a[i - 1], &b[j..])
        } else {
            j += 1;
            meets_any(&b[j - 1], &a[i..])
        };
        if met {
            return true;
        }
    }
    false
}

/// The edges of `ring` whose bounds meet `within`, by where they start in x.
fn edges_in(ring: &[PointNm], within: &RectNm) -> Vec<RingEdge> {
    let mut edges: Vec<RingEdge> = (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let bounds = RectNm::new(a, b);
            RingEdge { a, b, bounds }
        })
        .filter(|edge| edge.bounds.intersects(within))
        .collect();
    edges.sort_unstable_by_key(|edge| edge.bounds.min.x);
    edges
}

/// Whether `edge` meets one of `later`, which start in x where it does or
/// after, in order.
fn meets_any(edge: &RingEdge, later: &[RingEdge]) -> bool {
    later
        .iter()
        .take_while(|other| other.bounds.min.x <= edge.bounds.max.x)
        .filter(|other| other.bounds.intersects(&edge.bounds))
        .any(|other| segments_intersect(edge.a, edge.b, other.a, other.b))
}

#[cfg(test)]
#[path = "ring_cross_tests.rs"]
mod tests;
