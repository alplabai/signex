//! Pairs of shapes within reach of each other, for the checks that compare
//! objects the copper index does not hold (holes, silkscreen, mask
//! openings, courtyards): a sweep along x over their bounds, so the cost
//! follows what is near each shape, not the square of the count.

use std::cell::OnceCell;

use pcb_geom::{CutShape, PointNm, RectNm, Separation, Shape};

/// Every pair `(i, j)`, `i < j`, whose bounds come within `reach` nm, for
/// which `wanted(i, j)` holds. Each pair once.
pub(crate) fn near_pairs(
    shapes: &[Shape],
    reach: i64,
    mut wanted: impl FnMut(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    let bounds: Vec<_> = shapes.iter().map(|s| s.aabb().inflate(reach)).collect();
    let mut order: Vec<usize> = (0..shapes.len()).collect();
    order.sort_unstable_by_key(|&i| bounds[i].min.x);
    let mut out = Vec::new();
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if bounds[j].min.x > bounds[i].max.x {
                break;
            }
            let meet = bounds[i].min.y <= bounds[j].max.y && bounds[j].min.y <= bounds[i].max.y;
            if meet && wanted(i.min(j), i.max(j)) {
                out.push((i.min(j), i.max(j)));
            }
        }
    }
    out
}

/// How close `a` and `b` come: `None` when they are at least `limit` nm
/// apart; `Some(0)` when they touch or overlap; else the gap, under
/// `limit`, with the point between them.
pub(crate) fn gap_under(a: &Shape, b: &Shape, limit: i64) -> Option<(i64, pcb_geom::PointNm)> {
    cut_gap_under(a, &CutShape::new(a), b, &CutShape::new(b), limit)
}

/// [`gap_under`] of two shapes already cut into their pieces.
fn cut_gap_under(
    a: &Shape,
    cut_a: &CutShape,
    b: &Shape,
    cut_b: &CutShape,
    limit: i64,
) -> Option<(i64, PointNm)> {
    if cut_a.overlaps(cut_b) {
        return Some((0, overlap_point(a, b)));
    }
    let gap: Separation = cut_a.separation(cut_b);
    gap.is_under(limit)
        .then(|| (gap.distance_nm().min(limit - 1).max(0), gap.midpoint()))
}

/// The shapes of a [`near_pairs`] sweep, each cut into its convex pieces
/// the first time a pair asks, so a large filled drawing near many pads is
/// cut once, not once per pad.
pub(crate) struct CutShapes<'a> {
    shapes: &'a [Shape],
    cut: Vec<OnceCell<CutShape>>,
}

impl<'a> CutShapes<'a> {
    pub(crate) fn new(shapes: &'a [Shape]) -> Self {
        Self {
            shapes,
            cut: shapes.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    fn cut(&self, i: usize) -> &CutShape {
        self.cut[i].get_or_init(|| CutShape::new(&self.shapes[i]))
    }

    /// [`Shape::overlaps`] of shapes `i` and `j`.
    pub(crate) fn overlaps(&self, i: usize, j: usize) -> bool {
        self.cut(i).overlaps(self.cut(j))
    }

    /// [`Shape::separation`] of shapes `i` and `j`.
    pub(crate) fn separation(&self, i: usize, j: usize) -> Separation {
        self.cut(i).separation(self.cut(j))
    }

    /// [`gap_under`] of shapes `i` and `j`.
    pub(crate) fn gap_under(&self, i: usize, j: usize, limit: i64) -> Option<(i64, PointNm)> {
        let (a, b) = (&self.shapes[i], &self.shapes[j]);
        cut_gap_under(a, self.cut(i), b, self.cut(j), limit)
    }
}

/// Where two overlapping shapes meet, near enough to point at: the middle
/// of where their bounds meet.
fn overlap_point(a: &Shape, b: &Shape) -> PointNm {
    overlap_centre(&a.aabb(), &b.aabb())
}

/// The point halfway from `a` to `b`, in whole nm, rounded toward `a`.
pub(crate) fn midpoint(a: PointNm, b: PointNm) -> PointNm {
    PointNm::new(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2)
}

/// The middle of where the boxes `a` and `b` meet.
pub(crate) fn overlap_centre(a: &RectNm, b: &RectNm) -> PointNm {
    let lo = PointNm::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y));
    let hi = PointNm::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y));
    midpoint(lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlap_centre_is_the_middle_of_where_two_boxes_meet() {
        let p = PointNm::new;
        assert_eq!(midpoint(p(0, 0), p(5, -5)), p(2, -2));
        let a = RectNm::new(p(0, 0), p(10, 10));
        let b = RectNm::new(p(4, 6), p(20, 20));
        assert_eq!(overlap_centre(&a, &b), p(7, 8));
    }
}
