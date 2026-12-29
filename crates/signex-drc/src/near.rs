//! Pairs of shapes within reach of each other, for the checks that compare
//! objects the copper index does not hold (holes, silkscreen, mask
//! openings, courtyards): a sweep along x over their bounds, so the cost
//! follows what is near each shape, not the square of the count.

use std::cell::OnceCell;
use std::sync::Arc;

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

/// [`near_pairs`] of two lists in one: `shapes[..split]` against
/// `shapes[split..]`, never two shapes of one list. Each item scans only the
/// other list, so a long list of one kind (silkscreen) is not swept against
/// itself. The pairs and their order are those of [`near_pairs`] with a
/// `wanted` that refuses same-list pairs.
pub(crate) fn near_pairs_across(
    shapes: &[Shape],
    split: usize,
    reach: i64,
    mut wanted: impl FnMut(usize, usize) -> bool,
) -> Vec<(usize, usize)> {
    let bounds: Vec<_> = shapes.iter().map(|s| s.aabb().inflate(reach)).collect();
    let mut order: Vec<usize> = (0..shapes.len()).collect();
    order.sort_unstable_by_key(|&i| bounds[i].min.x);
    let mut rank = vec![0; shapes.len()];
    for (k, &i) in order.iter().enumerate() {
        rank[i] = k;
    }
    let (first, second): (Vec<usize>, Vec<usize>) = order.iter().partition(|&&i| i < split);
    let mut found = Vec::new();
    for (own, other) in [(&first, &second), (&second, &first)] {
        for &i in own {
            // The other list's shapes after `i` in the sweep order, while
            // they start within `i`'s reach along x.
            let start = other.partition_point(|&j| rank[j] < rank[i]);
            for &j in &other[start..] {
                if bounds[j].min.x > bounds[i].max.x {
                    break;
                }
                let meet = bounds[i].min.y <= bounds[j].max.y && bounds[j].min.y <= bounds[i].max.y;
                if meet && wanted(i.min(j), i.max(j)) {
                    found.push((rank[i], rank[j], (i.min(j), i.max(j))));
                }
            }
        }
    }
    found.sort_unstable_by_key(|&(a, b, _)| (a, b));
    found.into_iter().map(|(_, _, pair)| pair).collect()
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

/// The shapes of a [`near_pairs`] sweep, each made ready to measure the
/// first time a pair asks, so a large filled drawing near many pads is
/// prepared once, not once per pad.
pub(crate) struct CutShapes<'a> {
    shapes: &'a [Shape],
    cut: Vec<OnceCell<Measured>>,
}

/// A shape ready to measure. A polygon is kept as its edges, each a
/// capsule of the polygon's radius, and its ring: cutting a drawing of
/// tens of thousands of corners into convex pieces took seconds (review
/// of #4369), and the edges and the ring answer the same.
enum Measured {
    Cut(CutShape),
    Outline {
        edges: Vec<CutShape>,
        ring: Arc<[PointNm]>,
    },
}

/// Corners above which a polygon is measured by its edges: a pad's few
/// corners are cut as before, in microseconds.
const OUTLINE_CORNERS: usize = 32;

impl Measured {
    fn new(shape: &Shape) -> Self {
        let ring_radius = match shape {
            Shape::Polygon { ring, radius } if ring.len() > OUTLINE_CORNERS => Some((ring, radius)),
            _ => None,
        };
        let Some((ring, radius)) = ring_radius else {
            return Self::Cut(CutShape::new(shape));
        };
        let n = ring.len();
        let edges = (0..n)
            .map(|k| {
                CutShape::new(&Shape::Capsule {
                    a: ring[k],
                    b: ring[(k + 1) % n],
                    radius: *radius,
                })
            })
            .collect();
        Self::Outline {
            edges,
            ring: Arc::clone(ring),
        }
    }

    fn parts(&self) -> &[CutShape] {
        match self {
            Self::Cut(cut) => std::slice::from_ref(cut),
            Self::Outline { edges, .. } => edges,
        }
    }

    /// Whether `point` lies inside this shape's ring (non-zero winding, the
    /// rule a polygon's convex pieces follow); never for a shape with no
    /// ring.
    fn rings_round(&self, point: PointNm) -> bool {
        match self {
            Self::Cut(_) => false,
            Self::Outline { ring, .. } => winds_round(ring, point),
        }
    }
}

/// Two shapes meet when a piece or edge of one meets one of the other, or
/// when one lies wholly inside the other's ring, which no edge then
/// touches: a point of it inside the ring tells.
fn measured_overlap(a: &Measured, shape_a: &Shape, b: &Measured, shape_b: &Shape) -> bool {
    let meet = (a.parts().iter()).any(|p| b.parts().iter().any(|q| p.overlaps(q)));
    meet || a.rings_round(inner_point(shape_b)) || b.rings_round(inner_point(shape_a))
}

/// The nearest of the pieces and edges of two shapes that do not meet
/// (outside a ring its nearest point is on an edge), the first of equally
/// near pairs kept. Every measured shape has a piece; `shape_a` against
/// `shape_b` stands in were one to have none.
fn measured_separation(a: &Measured, shape_a: &Shape, b: &Measured, shape_b: &Shape) -> Separation {
    let pairs = (a.parts().iter()).flat_map(|p| b.parts().iter().map(move |q| p.separation(q)));
    let nearer = |nearest: Separation, gap: Separation| {
        if gap.is_nearer_than(&nearest) {
            gap
        } else {
            nearest
        }
    };
    pairs
        .reduce(nearer)
        .unwrap_or_else(|| shape_a.separation(shape_b))
}

/// A point inside `shape`: its centre, a track's first end, or a corner.
fn inner_point(shape: &Shape) -> PointNm {
    match shape {
        Shape::Disc { center, .. }
        | Shape::Rect { center, .. }
        | Shape::RoundRect { center, .. } => *center,
        Shape::Capsule { a, .. } => *a,
        Shape::Polygon { ring, .. } => ring.first().copied().unwrap_or(PointNm::ORIGIN),
    }
}

/// Whether `ring` winds round `point` (non-zero winding number). A point
/// on the ring may read either way; the edges meet anything there.
fn winds_round(ring: &[PointNm], point: PointNm) -> bool {
    let n = ring.len();
    let mut winding = 0i32;
    for k in 0..n {
        let (a, b) = (ring[k], ring[(k + 1) % n]);
        let side = i128::from(b.x - a.x) * i128::from(point.y - a.y)
            - i128::from(point.x - a.x) * i128::from(b.y - a.y);
        if a.y <= point.y {
            if b.y > point.y && side > 0 {
                winding += 1;
            }
        } else if b.y <= point.y && side < 0 {
            winding -= 1;
        }
    }
    winding != 0
}

impl<'a> CutShapes<'a> {
    pub(crate) fn new(shapes: &'a [Shape]) -> Self {
        Self {
            shapes,
            cut: shapes.iter().map(|_| OnceCell::new()).collect(),
        }
    }

    fn cut(&self, i: usize) -> &Measured {
        self.cut[i].get_or_init(|| Measured::new(&self.shapes[i]))
    }

    /// [`Shape::overlaps`] of shapes `i` and `j`.
    pub(crate) fn overlaps(&self, i: usize, j: usize) -> bool {
        let (a, b) = (&self.shapes[i], &self.shapes[j]);
        measured_overlap(self.cut(i), a, self.cut(j), b)
    }

    /// [`Shape::separation`] of shapes `i` and `j` that do not overlap.
    pub(crate) fn separation(&self, i: usize, j: usize) -> Separation {
        let (a, b) = (&self.shapes[i], &self.shapes[j]);
        measured_separation(self.cut(i), a, self.cut(j), b)
    }

    /// [`gap_under`] of shapes `i` and `j`.
    pub(crate) fn gap_under(&self, i: usize, j: usize, limit: i64) -> Option<(i64, PointNm)> {
        if self.overlaps(i, j) {
            return Some((0, overlap_point(&self.shapes[i], &self.shapes[j])));
        }
        let gap = self.separation(i, j);
        gap.is_under(limit)
            .then(|| (gap.distance_nm().min(limit - 1).max(0), gap.midpoint()))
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

    /// Discs and long capsules scattered by a fixed sequence, with equal
    /// left edges among them so the sweep order has ties.
    fn scattered(count: u64) -> Vec<Shape> {
        let mut seed = 0x2545_f491_u64;
        let mut next = move |modulo: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            i64::try_from((seed >> 33) % modulo).unwrap()
        };
        (0..count)
            .map(|k| {
                let at = PointNm::new(next(40) * 250, next(200) * 100);
                if k % 3 == 0 {
                    let to = PointNm::new(at.x + next(4_000), at.y + next(50));
                    Shape::Capsule {
                        a: at,
                        b: to,
                        radius: 50,
                    }
                } else {
                    Shape::Disc {
                        center: at,
                        radius: 30 + next(200),
                    }
                }
            })
            .collect()
    }

    /// Review of #4369: the silk-to-pad sweep asked about every silk/silk
    /// pair before dropping it. Across two lists, no same-list pair is
    /// asked about, and the pairs found, in their order, are those of the
    /// one-list sweep that refuses same-list pairs.
    #[test]
    fn rev4369_a_sweep_across_two_lists_never_asks_about_one_list_s_own_pairs() {
        let shapes = scattered(300);
        let split = 200;
        let mut own = 0;
        let across = near_pairs_across(&shapes, split, 120, |i, j| {
            own += usize::from((i < split) == (j < split));
            (i + j) % 5 != 0
        });
        assert_eq!(own, 0, "a same-list pair was asked about");
        let swept = near_pairs(&shapes, 120, |i, j| {
            i < split && j >= split && (i + j) % 5 != 0
        });
        assert!(swept.len() > 50, "the fixture finds pairs: {}", swept.len());
        assert_eq!(across, swept);
    }

    /// A star of `spikes` points round (0, 0), counter-clockwise, grown by
    /// `radius`: not convex, with notches a pad can sit in.
    fn star(spikes: u32, radius: i64) -> Shape {
        let corners = (0..2 * spikes).map(|k| {
            let turn = f64::from(k) * std::f64::consts::PI / f64::from(spikes);
            let reach = if k % 2 == 0 {
                10_000_000.0
            } else {
                4_000_000.0
            };
            PointNm::new((reach * turn.cos()) as i64, (reach * turn.sin()) as i64)
        });
        Shape::Polygon {
            ring: pcb_geom::ccw_ring(corners.collect()),
            radius,
        }
    }

    /// Pads all over and round the star: inside its core, in its notches,
    /// across its edges and outside, round, square, turned and long.
    fn pads_round_the_star() -> Vec<Shape> {
        let mut pads = Vec::new();
        for gx in -12..=12_i64 {
            for gy in -12..=12_i64 {
                let center = PointNm::new(gx * 1_000_000, gy * 1_000_000);
                pads.push(match (gx + gy).rem_euclid(3) {
                    0 => Shape::Disc {
                        center,
                        radius: 300_000,
                    },
                    1 => Shape::Rect {
                        center,
                        half_w: 400_000,
                        half_h: 150_000,
                        rotation_deg: 30.0,
                    },
                    _ => Shape::Capsule {
                        a: center,
                        b: PointNm::new(center.x + 700_000, center.y + 200_000),
                        radius: 100_000,
                    },
                });
            }
        }
        pads
    }

    /// Review of #4369: cutting a drawing of tens of thousands of corners
    /// into convex pieces took seconds, so a large polygon is measured by
    /// its edges and its ring. Each gap, overlap and nearest pair it gives
    /// is the one its convex pieces give.
    #[test]
    fn rev4369_a_large_polygon_measured_by_its_edges_matches_its_convex_pieces() {
        for radius in [0, 75_000] {
            let mut shapes = vec![star(40, radius)];
            shapes.extend(pads_round_the_star());
            let measured = CutShapes::new(&shapes);
            assert!(matches!(measured.cut(0), Measured::Outline { .. }));
            let (mut inside, mut near) = (0, 0);
            for j in 1..shapes.len() {
                let limit = 500_000;
                let by_edges = measured.gap_under(0, j, limit);
                assert_eq!(
                    by_edges,
                    gap_under(&shapes[0], &shapes[j], limit),
                    "pad {j}"
                );
                let overlaps = shapes[0].overlaps(&shapes[j]);
                assert_eq!(measured.overlaps(0, j), overlaps, "pad {j}");
                if !overlaps {
                    let pieces = shapes[0].separation(&shapes[j]);
                    let edges = measured.separation(0, j);
                    assert_eq!(edges.distance_nm(), pieces.distance_nm(), "pad {j}");
                    assert_eq!(edges.midpoint(), pieces.midpoint(), "pad {j}");
                }
                let whole = shapes[j].aabb().max.x.abs() < 3_000_000
                    && shapes[j].aabb().max.y.abs() < 3_000_000;
                inside += usize::from(whole && overlaps);
                near += usize::from(by_edges.is_some_and(|(gap, _)| gap > 0));
            }
            assert!(
                inside > 5 && near > 5,
                "the fixture covers both: {inside} {near}"
            );
        }
    }
}
