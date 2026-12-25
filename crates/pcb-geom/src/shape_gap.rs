//! How far apart two copper shapes are (#2222): the measure behind the
//! clearance check, exact in `i128` nm like [`Shape::overlaps`].
//!
//! A disc, a track and an oval are a segment with a radius; a rectangle is
//! a convex polygon, and a round-rect is its inset rectangle with the corner
//! radius (see `shape_overlap`). Only the witness point is rounded. Integer gap
//! comparisons use the floor of the squared distance in nm².

use crate::shape::{
    Shape, SquaredBounds, closest_on_segment, segment_distance_bounds, segments_intersect, within,
};
use crate::shape_overlap::{Core, inside_convex, separated};
use crate::units::PointNm;

/// The distance between two shapes, kept as a squared distance so a limit
/// is compared with no rounding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Separation {
    /// Bounds on the squared distance between the shapes' cores (segments or polygons).
    dist_sq: SquaredBounds,
    /// What the cores are swollen by: the sum of the two radii.
    reach: i64,
    /// The nearest point of each shape's core. Meaningless when the cores
    /// meet (distance 0): use [`Shape::overlaps`] and the bounds then.
    pub between: (PointNm, PointNm),
}

impl Separation {
    /// Whether the gap is smaller than `limit`; a gap of exactly `limit` is
    /// not. A limit of 0 or less is never undercut.
    pub fn is_under(&self, limit: i64) -> bool {
        if limit <= 0 {
            return false;
        }
        let reach = i128::from(limit) + i128::from(self.reach);
        self.dist_sq.floor < reach * reach
    }

    /// Whether the shapes touch or overlap. A positive gap below 1 nm
    /// also displays as zero, so distance_nm alone cannot decide this.
    pub(crate) fn touches(&self) -> bool {
        within(self.dist_sq.ceil, self.reach)
    }

    /// The gap in whole nm, rounded down. A sub-nm gap also gives zero.
    pub fn distance_nm(&self) -> i64 {
        (self.dist_sq.floor.isqrt() as i64 - self.reach).max(0)
    }

    /// Whether this gap is smaller than `other`'s.
    pub(crate) fn is_nearer_than(&self, other: &Separation) -> bool {
        if self.reach == other.reach {
            return self.dist_sq < other.dist_sq;
        }
        let gap = |s: &Separation| (s.dist_sq.floor as f64).sqrt() - s.reach as f64;
        gap(self) < gap(other)
    }

    /// The midpoint of [`Self::between`].
    pub fn midpoint(&self) -> PointNm {
        let (a, b) = self.between;
        PointNm::new(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2)
    }
}

impl Shape {
    /// How far apart the two shapes are. A polygon pad is measured piece by
    /// piece and the nearest pair wins; the pieces of one shape share their
    /// radius, so every pair has the same reach.
    pub fn separation(&self, other: &Shape) -> Separation {
        cores_separation(&self.cores(), &other.cores())
    }
}

/// [`Shape::separation`] of two shapes already reduced to their cores.
pub(crate) fn cores_separation(ours: &[Core], theirs: &[Core]) -> Separation {
    let mut nearest: Option<Separation> = None;
    for a in ours {
        for b in theirs {
            let reach = radius(a).max(0) + radius(b).max(0);
            let (dist_sq, between) = core_distance(a, b);
            if nearest.is_none_or(|n| dist_sq < n.dist_sq) {
                nearest = Some(Separation {
                    dist_sq,
                    reach,
                    between,
                });
            }
        }
    }
    nearest.unwrap_or(Separation {
        dist_sq: SquaredBounds::exact(0),
        reach: 0,
        between: (PointNm::ORIGIN, PointNm::ORIGIN),
    })
}

fn radius(core: &Core) -> i64 {
    match core {
        Core::Stadium { radius, .. } => *radius,
        Core::Polygon(_, radius) => *radius,
    }
}

/// The corners of a core and whether its last corner joins its first.
fn outline(core: &Core) -> (Vec<PointNm>, bool) {
    match core {
        Core::Stadium { a, b, .. } => (vec![*a, *b], false),
        Core::Polygon(poly, _) => (poly.clone(), true),
    }
}

fn core_distance(a: &Core, b: &Core) -> (SquaredBounds, (PointNm, PointNm)) {
    let (pa, closed_a) = outline(a);
    let (pb, closed_b) = outline(b);
    let first = |p: &[PointNm]| p.first().copied().unwrap_or(PointNm::ORIGIN);
    if cores_meet(a, b) {
        return (SquaredBounds::exact(0), (first(&pa), first(&pb)));
    }
    let from_a = nearest(&pa, &pb, closed_b, false);
    let from_b = nearest(&pb, &pa, closed_a, true);
    if from_b.0 < from_a.0 { from_b } else { from_a }
}

/// Whether the two cores share a point, touching included.
fn cores_meet(a: &Core, b: &Core) -> bool {
    match (a, b) {
        (Core::Stadium { a: p, b: q, .. }, Core::Stadium { a: r, b: s, .. }) => {
            segments_intersect(*p, *q, *r, *s)
        }
        (Core::Stadium { a: p, b: q, .. }, Core::Polygon(poly, _))
        | (Core::Polygon(poly, _), Core::Stadium { a: p, b: q, .. }) => {
            poly.len() >= 3
                && (inside_convex(poly, *p)
                    || inside_convex(poly, *q)
                    || (0..poly.len())
                        .any(|i| segments_intersect(*p, *q, poly[i], poly[(i + 1) % poly.len()])))
        }
        (Core::Polygon(p, _), Core::Polygon(q, _)) => {
            p.len() >= 3 && q.len() >= 3 && !(separated(p, q) || separated(q, p))
        }
    }
}

/// The nearest pair between a corner of `corners` and an edge of `edges`
/// (a closed ring, or a single segment): `(distance squared, (point on the
/// first shape, point on the second))`. `swap` says `corners` is the second.
fn nearest(
    corners: &[PointNm],
    edges: &[PointNm],
    closed: bool,
    swap: bool,
) -> (SquaredBounds, (PointNm, PointNm)) {
    let count = if closed { edges.len() } else { 1 };
    let mut best = (
        SquaredBounds::exact(i128::MAX),
        (PointNm::ORIGIN, PointNm::ORIGIN),
    );
    for &corner in corners {
        for i in 0..count {
            let (e0, e1) = (edges[i], edges[(i + 1) % edges.len()]);
            let d = segment_distance_bounds(e0, e1, corner);
            if d < best.0 {
                let foot = closest_on_segment(e0, e1, corner);
                best = (d, if swap { (foot, corner) } else { (corner, foot) });
            }
        }
    }
    best
}

#[cfg(test)]
#[path = "shape_gap_tests.rs"]
mod tests;
