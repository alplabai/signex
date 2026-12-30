//! Pairs of shapes within reach of each other, for the checks that compare
//! objects the copper index does not hold (holes, silkscreen, mask
//! openings, courtyards): a sweep along x over their bounds, so the cost
//! follows what is near each shape, not the square of the count.

use std::cell::OnceCell;

use pcb_geom::{CutShape, PointNm, Polygon, RectNm, Separation, Shape, normalised};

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

/// A shape ready to measure. A polygon of many corners is kept as the area
/// its ring encloses (`pcb_geom::normalised`, the area its convex pieces
/// cover) and that area's edges, each a capsule of the polygon's radius:
/// cutting a drawing of tens of thousands of corners into convex pieces
/// took seconds (review of #4369). A bridge, spike or edge that doubles
/// back encloses nothing, so it is measured as the pieces measure it: not
/// at all. See `docs/architecture/pcb-drc.md` for where the two can differ.
enum Measured {
    Cut(CutShape),
    Outline {
        edges: Vec<CutShape>,
        areas: Vec<Polygon>,
    },
}

/// Corners above which a polygon is measured by its area's edges: a pad's
/// few corners are cut as before, in microseconds.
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
        let areas = normalised(vec![Polygon::new(ring.to_vec(), Vec::new())]);
        // An outline that encloses nothing is cut as before.
        if areas.iter().all(|area| area.outer.len() < 3) {
            return Self::Cut(CutShape::new(shape));
        }
        let rings = (areas.iter()).flat_map(|area| std::iter::once(&area.outer).chain(&area.holes));
        let edges = rings
            .flat_map(|ring| {
                let n = ring.len();
                (0..n).map(move |k| {
                    CutShape::new(&Shape::Capsule {
                        a: ring[k],
                        b: ring[(k + 1) % n],
                        radius: *radius,
                    })
                })
            })
            .collect();
        Self::Outline { edges, areas }
    }

    fn parts(&self) -> &[CutShape] {
        match self {
            Self::Cut(cut) => std::slice::from_ref(cut),
            Self::Outline { edges, .. } => edges,
        }
    }

    /// Whether `point` lies in the area this shape's ring encloses; never
    /// for a shape kept cut.
    fn holds(&self, point: PointNm) -> bool {
        match self {
            Self::Cut(_) => false,
            Self::Outline { areas, .. } => areas.iter().any(|area| area.contains_point(point)),
        }
    }

    /// A point of `shape` as measured: a corner of its area for an outline.
    fn inner_point(&self, shape: &Shape) -> PointNm {
        let corner = match self {
            Self::Outline { areas, .. } => areas.iter().find_map(|a| a.outer.first().copied()),
            Self::Cut(_) => None,
        };
        corner.unwrap_or_else(|| inner_point(shape))
    }
}

/// Two shapes meet when a piece or edge of one meets one of the other, or
/// when one lies wholly inside the other's area, which no edge then
/// touches: a point of it inside the area tells.
fn measured_overlap(a: &Measured, shape_a: &Shape, b: &Measured, shape_b: &Shape) -> bool {
    let meet = (a.parts().iter()).any(|p| b.parts().iter().any(|q| p.overlaps(q)));
    meet || a.holds(b.inner_point(shape_b)) || b.holds(a.inner_point(shape_a))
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

    /// A ring through `corners` (mm), each edge to the next corner split
    /// into as many straight parts as the corner's count, so the ring has
    /// more corners than [`OUTLINE_CORNERS`] with the same outline.
    fn walked(corners: &[(i64, i64, i64)], radius: i64) -> Shape {
        let mm = |x: i64, y: i64| PointNm::new(x * 1_000_000, y * 1_000_000);
        let mut ring = Vec::new();
        for (k, &(x, y, parts)) in corners.iter().enumerate() {
            let (nx, ny, _) = corners[(k + 1) % corners.len()];
            let (from, to) = (mm(x, y), mm(nx, ny));
            for step in 0..parts {
                ring.push(PointNm::new(
                    from.x + (to.x - from.x) * step / parts,
                    from.y + (to.y - from.y) * step / parts,
                ));
            }
        }
        assert!(ring.len() > OUTLINE_CORNERS);
        Shape::Polygon {
            ring: pcb_geom::ccw_ring(ring),
            radius,
        }
    }

    /// A square with a square hole, the hole joined to the outside by a
    /// bridge walked both ways (a keyhole).
    fn keyhole(radius: i64) -> Shape {
        walked(
            &[
                (8, 0, 4),
                (8, 8, 8),
                (-8, 8, 8),
                (-8, -8, 8),
                (8, -8, 4),
                (8, 0, 1),
                (3, 0, 1),
                (3, -3, 2),
                (-3, -3, 2),
                (-3, 3, 2),
                (3, 3, 1),
                (3, 0, 1),
            ],
            radius,
        )
    }

    /// Two squares joined by a bridge across the empty space between them,
    /// walked both ways: the bridge encloses nothing.
    fn islands(radius: i64) -> Shape {
        walked(
            &[
                (-2, 0, 2),
                (-2, 4, 4),
                (-10, 4, 4),
                (-10, -4, 4),
                (-2, -4, 2),
                (-2, 0, 1),
                (2, 0, 2),
                (2, -4, 4),
                (10, -4, 4),
                (10, 4, 4),
                (2, 4, 2),
                (2, 0, 1),
            ],
            radius,
        )
    }

    /// A square with a spike walked out into empty space and back: the
    /// spike encloses nothing. The old code kept every edge of the ring, so
    /// the spike's edges met and came near pads the pieces never print.
    fn spiked(radius: i64) -> Shape {
        walked(
            &[
                (4, 0, 7),
                (11, 0, 7),
                (4, 0, 4),
                (4, 4, 8),
                (-4, 4, 8),
                (-4, -4, 8),
                (4, -4, 4),
            ],
            radius,
        )
    }

    /// A ring that crosses itself at the origin (a bowtie).
    fn bowtie(radius: i64) -> Shape {
        walked(
            &[(-8, -6, 10), (8, 6, 10), (8, -6, 10), (-8, 6, 10)],
            radius,
        )
    }

    /// A test polygon grown by the radius it is given.
    type PolygonOfRadius = fn(i64) -> Shape;

    /// Pads all over and round the star: inside its core, in its notches,
    /// across its edges and outside, round, square, turned and long. The
    /// grid is off the millimetre so no pad is equally near two edges, where
    /// either edge's place is as near.
    fn pads_round_the_star() -> Vec<Shape> {
        let mut pads = Vec::new();
        for gx in -12..=12_i64 {
            for gy in -12..=12_i64 {
                let center = PointNm::new(gx * 1_000_000 + 130_000, gy * 1_000_000 + 70_000);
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
    /// the edges of the area it encloses. Each gap, overlap and nearest pair
    /// it gives is the one the convex pieces of the printed area give: for
    /// a plain ring, a ring with a hole opened by a bridge and two islands
    /// joined by a bridge that encloses nothing (the ring's own pieces), a
    /// square with a spike that encloses nothing, and a ring that crosses
    /// itself (the pieces of the two areas it encloses; ear clipping the
    /// crossing ring itself covers another area), at radius 0 and grown.
    /// Some pads lie wholly inside, met by no edge, so the area is asked.
    #[test]
    fn rev4369_a_large_polygon_measured_by_its_edges_matches_its_convex_pieces() {
        let polygons: [(&str, PolygonOfRadius); 5] = [
            ("star", |radius| star(40, radius)),
            ("keyhole", keyhole),
            ("islands", islands),
            ("spiked", spiked),
            ("bowtie", bowtie),
        ];
        for (name, polygon) in polygons {
            for radius in [0, 75_000] {
                let polygon = polygon(radius);
                let printed = if name == "bowtie" {
                    enclosed_areas(&polygon, radius)
                } else {
                    vec![polygon.clone()]
                };
                let (meets, inside, near) = matches_its_pieces(polygon, &printed);
                assert!(
                    meets > 5 && inside > 5 && near > 5,
                    "{name} r={radius}: the fixture covers all: {meets} {inside} {near}"
                );
            }
        }
    }

    /// The two areas a bowtie's ring encloses, each as a polygon of
    /// `radius`.
    fn enclosed_areas(polygon: &Shape, radius: i64) -> Vec<Shape> {
        let Shape::Polygon { ring, .. } = polygon else {
            return Vec::new();
        };
        let areas = normalised(vec![Polygon::new(ring.to_vec(), Vec::new())]);
        assert_eq!(areas.len(), 2, "a bowtie encloses two triangles");
        (areas.into_iter())
            .map(|area| Shape::Polygon {
                ring: pcb_geom::ccw_ring(area.outer),
                radius,
            })
            .collect()
    }

    /// Measures `polygon` against every pad by its edges and by the convex
    /// pieces of `printed`, which must agree; how many pads it meets, how
    /// many of those lie wholly inside (met by no edge) and how many it
    /// comes near.
    fn matches_its_pieces(polygon: Shape, printed: &[Shape]) -> (usize, usize, usize) {
        let mut shapes = vec![polygon];
        shapes.extend(pads_round_the_star());
        let measured = CutShapes::new(&shapes);
        assert!(matches!(measured.cut(0), Measured::Outline { .. }));
        let (mut meets, mut inside, mut near) = (0, 0, 0);
        for j in 1..shapes.len() {
            let (polygon, pad) = (&shapes[0], &shapes[j]);
            let limit = 500_000;
            let overlaps = printed.iter().any(|area| area.overlaps(pad));
            assert_eq!(measured.overlaps(0, j), overlaps, "{pad:?}");
            let by_edges = measured.gap_under(0, j, limit);
            if overlaps {
                assert_eq!(by_edges, Some((0, overlap_point(polygon, pad))), "{pad:?}");
            } else {
                let pieces = (printed.iter().map(|area| area.separation(pad)))
                    .reduce(|n, gap| if gap.is_nearer_than(&n) { gap } else { n })
                    .expect("a printed area");
                let edges = measured.separation(0, j);
                assert_eq!(edges.distance_nm(), pieces.distance_nm(), "{pad:?}");
                assert_eq!(edges.midpoint(), pieces.midpoint(), "{pad:?}");
                assert_eq!(by_edges.is_some(), pieces.is_under(limit), "{pad:?}");
                if let Some((_, at)) = by_edges {
                    assert_eq!(at, pieces.midpoint(), "{pad:?}");
                }
            }
            let pad_cut = CutShape::new(pad);
            let by_an_edge = (measured.cut(0).parts().iter()).any(|edge| edge.overlaps(&pad_cut));
            meets += usize::from(overlaps);
            inside += usize::from(overlaps && !by_an_edge);
            near += usize::from(by_edges.is_some_and(|(gap, _)| gap > 0));
        }
        (meets, inside, near)
    }
}
