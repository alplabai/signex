//! Pour fills as an R-tree of their ring edges (#3616): what the design
//! rule check measures other copper, and other fills, against. Each query
//! reads the edges near what it measures, so the cost follows the copper
//! close to an item, not the size of the fills.

use std::cell::LazyCell;
use std::collections::BTreeMap;

use rstar::{AABB, Envelope, RTree, RTreeObject};

use crate::index::envelope_of;
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::{Shape, closest_on_segment, orientation};
use crate::shape_gap::{Separation, cores_separation};
use crate::shape_overlap::{Core, any_cores_overlap};
use crate::units::PointNm;

/// A piece of one fill: the fill's place in the list the index was built
/// from, and the piece's place in that fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PieceId {
    fill: usize,
    piece: usize,
}

/// One edge of a piece's outer ring or of one of its holes.
struct Edge {
    of: PieceId,
    a: PointNm,
    b: PointNm,
    envelope: AABB<[i128; 2]>,
}

/// The nearest pair of edges found so far for each pair of fills.
type NearestEdges<'a> = BTreeMap<(usize, usize), (Separation, (&'a Edge, &'a Edge))>;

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
    of: PieceId,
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

/// The edges and pieces of a list of fills, each fill on its layer mask.
pub struct FillIndex {
    edges: RTree<Edge>,
    pieces: RTree<Piece>,
    layers: Vec<u32>,
}

impl FillIndex {
    /// The index of `fills`: per fill, its copper layers as a
    /// [`crate::layer_bit`] mask and its pieces.
    pub fn new<'a>(fills: impl IntoIterator<Item = (u32, &'a [Polygon])>) -> Self {
        let (mut edges, mut pieces, mut layers) = (Vec::new(), Vec::new(), Vec::new());
        for (fill, (mask, polygons)) in fills.into_iter().enumerate() {
            layers.push(mask);
            for (piece, polygon) in polygons.iter().enumerate() {
                let of = PieceId { fill, piece };
                if let (Some(bounds), Some(&corner)) = (polygon.bounds(), polygon.outer.first()) {
                    let envelope = envelope_of(&bounds);
                    pieces.push(Piece {
                        of,
                        corner,
                        bounds,
                        envelope,
                    });
                }
                for ring in std::iter::once(&polygon.outer).chain(&polygon.holes) {
                    for (i, &a) in ring.iter().enumerate() {
                        let b = ring[(i + 1) % ring.len()];
                        let envelope = envelope_of(&RectNm::new(a, b));
                        edges.push(Edge { of, a, b, envelope });
                    }
                }
            }
        }
        FillIndex {
            edges: RTree::bulk_load(edges),
            pieces: RTree::bulk_load(pieces),
            layers,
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
        let takes = |fill: usize| self.layers[fill] & layers != 0 && want(fill);
        let query = envelope_of(&shape.aabb().inflate(reach));
        // Reduced once for all edges: a polygon is split into triangles.
        let cores = LazyCell::new(|| shape.cores());
        let mut nearest: BTreeMap<usize, (Separation, &Edge)> = BTreeMap::new();
        for edge in self.edges.locate_in_envelope_intersecting(&query) {
            if takes(edge.of.fill) {
                keep_nearest(
                    &mut nearest,
                    edge.of.fill,
                    cores_separation(&cores, &[edge.core()]),
                    edge,
                );
            }
        }
        let p = point_on(shape);
        let mut gaps: Vec<FillGap> = nearest
            .into_iter()
            .map(|(fill, (gap, edge))| {
                let touches = any_cores_overlap(&cores, &[edge.core()]);
                FillGap {
                    fill,
                    touches,
                    separation: Some(gap),
                    at: if touches {
                        closest_on_segment(edge.a, edge.b, p)
                    } else {
                        gap.midpoint()
                    },
                }
            })
            .collect();
        // Copper wholly inside a piece meets none of its edges.
        let point = envelope_of(&RectNm::point(p));
        for piece in self.pieces.locate_in_envelope_intersecting(&point) {
            let fill = piece.of.fill;
            let touching = gaps.iter().any(|g| g.fill == fill && g.touches);
            if takes(fill) && !touching && self.holds(piece, p) {
                mark_touching(&mut gaps, fill, p);
            }
        }
        gaps.sort_by_key(|g| g.fill);
        gaps
    }

    /// Every pair of fills on a shared layer that `want` takes (`want(a,
    /// b)` with `a < b`) and that come within `reach` of each other or
    /// share a point: `(a, gap)`, the gap naming `b` and its nearest edges,
    /// in pair order.
    pub fn near_pairs(
        &self,
        reach: i64,
        want: impl Fn(usize, usize) -> bool,
    ) -> Vec<(usize, FillGap)> {
        let takes =
            |a: usize, b: usize| a < b && self.layers[a] & self.layers[b] != 0 && want(a, b);
        let count = self.layers.len();
        let paired: Vec<bool> = (0..count)
            .map(|a| (0..count).any(|b| takes(a.min(b), a.max(b))))
            .collect();
        // An edge is measured from the first fill of its pairs, and only where
        // the second can be within reach: most edges of a plane are near no
        // other fill (#4139).
        let bounds = self.fill_bounds();
        let near: Vec<Vec<AABB<[i128; 2]>>> = (0..count)
            .map(|a| {
                (a + 1..count)
                    .filter(|&b| takes(a, b))
                    .filter_map(|b| Some(envelope_of(&bounds[b]?.inflate(reach))))
                    .collect()
            })
            .collect();
        let can_pair = |e: &&Edge| near[e.of.fill].iter().any(|n| n.intersects(&e.envelope));
        let mut nearest = NearestEdges::new();
        for edge in self.edges.iter().filter(can_pair) {
            let query = envelope_of(&RectNm::new(edge.a, edge.b).inflate(reach));
            for other in self.edges.locate_in_envelope_intersecting(&query) {
                let key = (edge.of.fill, other.of.fill);
                if takes(key.0, key.1) {
                    let gap = edge.shape().separation(&other.shape());
                    keep_nearest(&mut nearest, key, gap, (edge, other));
                }
            }
        }
        let mut pairs: BTreeMap<(usize, usize), Vec<FillGap>> = nearest
            .into_iter()
            .map(|((a, b), (gap, (edge, other)))| {
                // Two edges of no width share a point exactly at 0 nm.
                let touches = gap.touches();
                let found = FillGap {
                    fill: b,
                    touches,
                    separation: Some(gap),
                    at: if touches {
                        crossing(edge, other)
                    } else {
                        gap.midpoint()
                    },
                };
                ((a, b), vec![found])
            })
            .collect();
        // A piece wholly inside another fill's piece meets none of its edges.
        for piece in self.pieces.iter().filter(|p| paired[p.of.fill]) {
            let corner = envelope_of(&RectNm::point(piece.corner));
            for outer in self.pieces.locate_in_envelope_intersecting(&corner) {
                let (a, b) = (piece.of.fill, outer.of.fill);
                let (a, b) = (a.min(b), a.max(b));
                if !takes(a, b) {
                    continue;
                }
                let gaps = pairs.entry((a, b)).or_default();
                if !gaps.iter().any(|g| g.touches) && self.holds(outer, piece.corner) {
                    mark_touching(gaps, b, piece.corner);
                }
            }
        }
        pairs
            .into_iter()
            .flat_map(|((a, _), gaps)| gaps.into_iter().map(move |g| (a, g)))
            .collect()
    }

    /// The bounds of each fill; `None` for one with no piece.
    fn fill_bounds(&self) -> Vec<Option<RectNm>> {
        let mut bounds: Vec<Option<RectNm>> = vec![None; self.layers.len()];
        for piece in &self.pieces {
            let held = &mut bounds[piece.of.fill];
            *held = Some(held.map_or(piece.bounds, |b| b.union(&piece.bounds)));
        }
        bounds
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
            .filter(|edge| edge.of == piece.of && edge.crosses_ray(p))
            .count();
        crossings % 2 == 1
    }
}

/// Keep `gap` and what it was measured to for `key` when it is the first
/// or nearer than the one held.
fn keep_nearest<K: Ord, V>(
    nearest: &mut BTreeMap<K, (Separation, V)>,
    key: K,
    gap: Separation,
    to: V,
) {
    match nearest.get(&key) {
        Some((held, _)) if !gap.is_nearer_than(held) => {}
        _ => {
            nearest.insert(key, (gap, to));
        }
    }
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

/// Mark the gap of `fill` touching at `at`, adding one when it has none.
fn mark_touching(gaps: &mut Vec<FillGap>, fill: usize, at: PointNm) {
    match gaps.iter_mut().find(|g| g.fill == fill) {
        Some(gap) => {
            gap.touches = true;
            gap.at = at;
        }
        None => gaps.push(FillGap {
            fill,
            touches: true,
            separation: None,
            at,
        }),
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
