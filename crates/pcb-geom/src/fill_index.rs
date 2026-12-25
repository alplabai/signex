//! Pour fills as R-trees of their ring edges (#3616): what the design
//! rule check measures other copper, and other fills, against. Each query
//! reads the edges near what it measures, so the cost follows the copper
//! close to an item, not the size of the fills.

use std::cell::LazyCell;

use rstar::{AABB, RTree, RTreeObject};

use crate::index::envelope_of;
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::{Shape, closest_on_segment, orientation};
use crate::shape_gap::{Separation, cores_separation};
use crate::shape_overlap::{Core, any_cores_overlap};
use crate::units::PointNm;
use crate::workers::{Workers, results_on};

/// One edge of a piece's outer ring or of one of its holes.
struct Edge {
    /// The piece's place in its fill.
    piece: usize,
    a: PointNm,
    b: PointNm,
    envelope: AABB<[i128; 2]>,
}

impl Edge {
    fn shape(&self) -> Shape {
        Shape::Capsule {
            a: self.a,
            b: self.b,
            radius: 0,
        }
    }

    /// The one core of [`Self::shape`].
    fn core(&self) -> Core {
        Core::Stadium {
            a: self.a,
            b: self.b,
            radius: 0,
        }
    }

    /// Whether the edge crosses the ray from `p` towards +x; half open in
    /// y, so a corner on the ray counts once.
    fn crosses_ray(&self, p: PointNm) -> bool {
        let (a, b) = (self.a, self.b);
        (a.y > p.y) != (b.y > p.y) && (orientation(a, b, p) > 0) == (b.y > a.y)
    }
}

impl RTreeObject for Edge {
    type Envelope = AABB<[i128; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.envelope
    }
}

/// A piece's bounds and a corner of its outer ring.
struct Piece {
    /// Its place in its fill.
    piece: usize,
    corner: PointNm,
    bounds: RectNm,
    envelope: AABB<[i128; 2]>,
}

impl RTreeObject for Piece {
    type Envelope = AABB<[i128; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.envelope
    }
}

/// How near one fill comes to a shape or to another fill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillGap {
    /// The fill, by its place in the list the index was built from.
    pub fill: usize,
    /// They share a point: an edge meets the other copper, or one lies
    /// inside the other.
    pub touches: bool,
    /// The gap to the nearest edge within reach; `None` when only lying
    /// inside the fill found it.
    pub separation: Option<Separation>,
    /// Where: for a touch, a point of the fill's edge near it (or the point
    /// found inside the fill); else the middle of the gap.
    pub at: PointNm,
}

/// A list of fills, each with its own edges and pieces: what is measured to
/// one fill never depends on the others, and each is a job of its own (#4139).
pub struct FillIndex {
    fills: Vec<IndexedFill>,
}

/// The edges and pieces of one fill on its layer mask.
struct IndexedFill {
    layers: u32,
    /// The bounds of all its pieces; `None` for a fill with none.
    bounds: Option<RectNm>,
    edges: RTree<Edge>,
    pieces: RTree<Piece>,
}

impl FillIndex {
    /// The index of `fills`, made on `workers`: per fill, its copper layers
    /// as a [`crate::layer_bit`] mask and its pieces.
    pub fn new<'a>(
        fills: impl IntoIterator<Item = (u32, &'a [Polygon])>,
        workers: &dyn Workers,
    ) -> Self {
        let fills: Vec<(u32, &[Polygon])> = fills.into_iter().collect();
        FillIndex {
            fills: results_on(workers, fills.len(), |at| {
                let (layers, pieces) = fills[at];
                IndexedFill::new(layers, pieces)
            }),
        }
    }

    /// The fills on `layers` that `want` takes and that come within
    /// `reach` of `shape`, touch it or hold it: each once, with its nearest
    /// gap, in fill order.
    pub fn near_shape(
        &self,
        shape: &Shape,
        layers: u32,
        reach: i64,
        want: impl Fn(usize) -> bool,
    ) -> Vec<FillGap> {
        let within = shape.aabb().inflate(reach);
        // Reduced once for all fills: a polygon is split into triangles.
        let cores = LazyCell::new(|| shape.cores());
        (self.fills.iter().enumerate())
            .filter(|(_, fill)| fill.layers & layers != 0 && fill.comes_into(&within))
            .filter(|&(at, _)| want(at))
            .filter_map(|(at, fill)| fill.gap_to_shape(at, &cores, point_on(shape), &within))
            .collect()
    }

    /// Every pair of fills on a shared layer that `want` takes (`want(a,
    /// b)` with `a < b`) and that come within `reach` of each other or
    /// share a point: `(a, gap)`, the gap naming `b` and its nearest edges,
    /// in pair order. Each pair is a job of `workers`.
    pub fn near_pairs(
        &self,
        reach: i64,
        want: impl Fn(usize, usize) -> bool,
        workers: &dyn Workers,
    ) -> Vec<(usize, FillGap)> {
        let near = |one: &IndexedFill, two: &IndexedFill| {
            one.layers & two.layers != 0
                && (one.bounds).is_some_and(|bounds| two.comes_into(&bounds.inflate(reach)))
        };
        let pairs: Vec<(usize, usize)> = (0..self.fills.len())
            .flat_map(|a| (a + 1..self.fills.len()).map(move |b| (a, b)))
            .filter(|&(a, b)| near(&self.fills[a], &self.fills[b]) && want(a, b))
            .collect();
        let gaps = results_on(workers, pairs.len(), |at| {
            let (a, b) = pairs[at];
            self.fills[a].gap_to_fill(b, &self.fills[b], reach)
        });
        (pairs.into_iter().zip(gaps))
            .filter_map(|((a, _), gap)| Some((a, gap?)))
            .collect()
    }
}

impl IndexedFill {
    fn new(layers: u32, polygons: &[Polygon]) -> Self {
        let (mut edges, mut pieces) = (Vec::new(), Vec::new());
        for (piece, polygon) in polygons.iter().enumerate() {
            if let (Some(bounds), Some(&corner)) = (polygon.bounds(), polygon.outer.first()) {
                let envelope = envelope_of(&bounds);
                pieces.push(Piece {
                    piece,
                    corner,
                    bounds,
                    envelope,
                });
            }
            for ring in std::iter::once(&polygon.outer).chain(&polygon.holes) {
                for (i, &a) in ring.iter().enumerate() {
                    let b = ring[(i + 1) % ring.len()];
                    let envelope = envelope_of(&RectNm::new(a, b));
                    edges.push(Edge {
                        piece,
                        a,
                        b,
                        envelope,
                    });
                }
            }
        }
        IndexedFill {
            layers,
            bounds: (pieces.iter().map(|p| p.bounds)).reduce(|all, b| all.union(&b)),
            edges: RTree::bulk_load(edges),
            pieces: RTree::bulk_load(pieces),
        }
    }

    fn comes_into(&self, area: &RectNm) -> bool {
        self.bounds.is_some_and(|b| b.intersects(area))
    }

    /// The gap from the shape of `cores` holding the point `p` to this fill,
    /// the `at`th, looked for in `within`.
    fn gap_to_shape(
        &self,
        at: usize,
        cores: &[Core],
        p: PointNm,
        within: &RectNm,
    ) -> Option<FillGap> {
        let query = envelope_of(within);
        let gaps = (self.edges.locate_in_envelope_intersecting(&query))
            .map(|edge| (cores_separation(cores, &[edge.core()]), edge));
        let gap = nearest_of(at, gaps, |(gap, edge)| {
            if any_cores_overlap(cores, &[edge.core()]) {
                (true, closest_on_segment(edge.a, edge.b, p))
            } else {
                (false, gap.midpoint())
            }
        });
        // Copper wholly inside a piece meets none of its edges.
        if !gap.is_some_and(|g| g.touches) && self.holds_point(p) {
            return Some(touching_at(gap, at, p));
        }
        gap
    }

    /// The gap from this fill to `other`, the `at`th, within `reach`.
    fn gap_to_fill(&self, at: usize, other: &IndexedFill, reach: i64) -> Option<FillGap> {
        // Most edges of a plane are near no other fill, so only those within
        // reach of the other's bounds are measured (#4139).
        let close = envelope_of(&other.bounds?.inflate(reach));
        let edges = self.edges.locate_in_envelope_intersecting(&close);
        let gaps = edges.flat_map(|edge| {
            let query = envelope_of(&RectNm::new(edge.a, edge.b).inflate(reach));
            (other.edges.locate_in_envelope_intersecting(&query))
                .map(move |to| (edge.shape().separation(&to.shape()), (edge, to)))
        });
        let gap = nearest_of(at, gaps, |(gap, (edge, to))| {
            // Two edges of no width share a point exactly at 0 nm.
            if gap.touches() {
                (true, crossing(edge, to))
            } else {
                (false, gap.midpoint())
            }
        });
        if gap.is_some_and(|g| g.touches) {
            return gap;
        }
        // A piece wholly inside the other fill's piece meets none of its edges.
        let inside = (self.corner_in(other)).or_else(|| other.corner_in(self));
        inside.map_or(gap, |corner| Some(touching_at(gap, at, corner)))
    }

    /// The corner of one of this fill's pieces that lies in `other`'s copper.
    fn corner_in(&self, other: &IndexedFill) -> Option<PointNm> {
        (self.pieces.iter().map(|piece| piece.corner)).find(|&corner| other.holds_point(corner))
    }

    fn holds_point(&self, p: PointNm) -> bool {
        let point = envelope_of(&RectNm::point(p));
        (self.pieces.locate_in_envelope_intersecting(&point)).any(|piece| self.holds(piece, p))
    }

    /// Whether `p` lies in the copper of `piece`: an odd number of its
    /// edges, outer ring and holes, cross the ray from `p` towards +x.
    fn holds(&self, piece: &Piece, p: PointNm) -> bool {
        if !piece.bounds.contains_point(p) {
            return false;
        }
        let ray = envelope_of(&RectNm::new(p, PointNm::new(piece.bounds.max.x, p.y)));
        let crossings = self
            .edges
            .locate_in_envelope_intersecting(&ray)
            .filter(|edge| edge.piece == piece.piece && edge.crosses_ray(p))
            .count();
        crossings % 2 == 1
    }
}

/// The nearest of `gaps`, each with what it was measured to, as the gap to
/// `fill`. `place` says whether the two touch, and where. Of equally near
/// gaps the leftmost place wins, then the lowest y: the tree gives the edges
/// in an order that depends on all of the fill's copper.
fn nearest_of<T>(
    fill: usize,
    gaps: impl Iterator<Item = (Separation, T)>,
    place: impl Fn(&(Separation, T)) -> (bool, PointNm),
) -> Option<FillGap> {
    let nearest = gaps.reduce(|held, next| {
        let is_better = next.0.is_nearer_than(&held.0)
            || (!held.0.is_nearer_than(&next.0) && place(&next).1 < place(&held).1);
        if is_better { next } else { held }
    })?;
    let (touches, at) = place(&nearest);
    Some(FillGap {
        fill,
        touches,
        separation: Some(nearest.0),
        at,
    })
}

/// Where two edges that share a point meet: their crossing, or for two
/// edges along one line, the first corner of `e` on `f`.
fn crossing(e: &Edge, f: &Edge) -> PointNm {
    let (r, s) = (e.b.minus(e.a), f.b.minus(f.a));
    let denominator = r.cross(s);
    if denominator == 0 {
        let on_f = |p: PointNm| closest_on_segment(f.a, f.b, p) == p;
        return [e.a, e.b].into_iter().find(|&p| on_f(p)).unwrap_or(f.a);
    }
    let t = f.a.minus(e.a).cross(s) as f64 / denominator as f64;
    PointNm::new(
        e.a.x + (r.x as f64 * t).round() as i64,
        e.a.y + (r.y as f64 * t).round() as i64,
    )
}

/// `gap` to `fill` as a touch at `at`, where one lies inside the other.
fn touching_at(gap: Option<FillGap>, fill: usize, at: PointNm) -> FillGap {
    FillGap {
        fill,
        touches: true,
        separation: gap.and_then(|g| g.separation),
        at,
    }
}

/// A point of `shape`'s copper.
fn point_on(shape: &Shape) -> PointNm {
    match shape {
        Shape::Disc { center, .. }
        | Shape::Rect { center, .. }
        | Shape::RoundRect { center, .. } => *center,
        Shape::Capsule { a, .. } => *a,
        Shape::Polygon { ring, .. } => ring.first().copied().unwrap_or(PointNm::ORIGIN),
    }
}

#[cfg(test)]
#[path = "fill_index_tests.rs"]
mod tests;
