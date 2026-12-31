//! Polygons with holes in integer nm and the boolean operations on them:
//! union, difference, intersection and offset (#2216). Zone fills are built
//! from these.
//!
//! The operations run on the `i_overlay` crate's 64-bit integer engine, so
//! a result vertex is an exact nm value and no float rounding moves it. The
//! crate choice: `docs/DECISIONS.md` (2026-11-15, #2216).

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{Overlay, ShapeType};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::{IntContour, IntShape};
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::{IntLineJoin, IntOutlineStyle};

use crate::rect::RectNm;
use crate::shape_overlap::point_in_polygon;
use crate::units::PointNm;

/// Points a full turn of an offset's rounded corner is cut into (a power
/// of two).
pub const OFFSET_ARC_POINTS: u32 = 64;

/// One area of copper: an outer ring and the rings cut out of it.
///
/// A result of the operations below has its outer ring counter-clockwise
/// (positive area, y up), its holes clockwise, no closing vertex repeated
/// and every hole inside the outer ring. An input may wind either way.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Polygon {
    pub outer: Vec<PointNm>,
    pub holes: Vec<Vec<PointNm>>,
}

impl Polygon {
    pub fn new(outer: Vec<PointNm>, holes: Vec<Vec<PointNm>>) -> Self {
        Polygon { outer, holes }
    }

    /// The bounds of the outer ring; `None` for an empty one.
    pub fn bounds(&self) -> Option<RectNm> {
        RectNm::bounding(self.outer.iter().copied())
    }

    /// Whether `p` lies in or on the outer ring and in none of the holes. A
    /// point on a hole's edge counts as in the hole.
    pub fn contains_point(&self, p: PointNm) -> bool {
        self.outer.len() >= 3
            && point_in_polygon(&self.outer, p)
            && !self
                .holes
                .iter()
                .any(|hole| hole.len() >= 3 && point_in_polygon(hole, p))
    }

    /// Twice the area, exact: the outer ring's less the holes'.
    pub fn twice_area(&self) -> i128 {
        twice_signed_area(&self.outer).abs()
            - self
                .holes
                .iter()
                .map(|h| twice_signed_area(h).abs())
                .sum::<i128>()
    }

    /// Twice the area inside the outer ring, exact, holes not subtracted:
    /// what a pour's island-area limit measures (#4322).
    pub fn twice_outer_area(&self) -> i128 {
        twice_signed_area(&self.outer).abs()
    }

    /// The shape the overlay engine reads: outer ring counter-clockwise,
    /// holes clockwise, so a non-zero fill keeps a hole open even where it
    /// overlaps another polygon of the same operand.
    fn to_shape(&self) -> IntShape<i64> {
        std::iter::once(wound(&self.outer, true))
            .chain(self.holes.iter().map(|h| wound(h, false)))
            .collect()
    }

    /// Whether `other` has the same outer ring and the same holes as this
    /// polygon, each ring from any start vertex and in either winding.
    /// A hole is looked for only among the holes of its [`ring_key`], so a
    /// hatched fill's many holes are matched without comparing each pair.
    fn has_rings_of(&self, other: &Polygon) -> bool {
        if !same_ring(&self.outer, &other.outer) || self.holes.len() != other.holes.len() {
            return false;
        }
        let mut keyed: Vec<(RingKey, usize)> = (other.holes.iter().enumerate())
            .map(|(i, hole)| (ring_key(hole), i))
            .collect();
        keyed.sort_unstable();
        self.holes.iter().all(|hole| {
            let key = ring_key(hole);
            let from = keyed.partition_point(|(k, _)| *k < key);
            keyed[from..]
                .iter()
                .take_while(|(k, _)| *k == key)
                .any(|&(_, i)| same_ring(hole, &other.holes[i]))
        })
    }

    fn from_shape(shape: IntShape<i64>) -> Self {
        let mut rings = shape
            .into_iter()
            .map(|ring| ring.into_iter().map(|p| PointNm::new(p.x, p.y)).collect());
        let outer = rings.next().unwrap_or_default();
        Polygon {
            outer,
            holes: rings.collect(),
        }
    }
}

/// Twice the signed area of a ring (positive counter-clockwise, y up).
pub fn twice_signed_area(ring: &[PointNm]) -> i128 {
    (0..ring.len())
        .map(|i| ring[i].cross(ring[(i + 1) % ring.len()]))
        .sum()
}

/// A ring's corner count and smallest corner: two rings [`same_ring`]
/// calls one always share it.
type RingKey = (usize, Option<PointNm>);

fn ring_key(ring: &[PointNm]) -> RingKey {
    (ring.len(), ring.iter().min().copied())
}

/// Whether `a` and `b` are one ring: the same vertices in the same cyclic
/// order, from any start and in either direction.
fn same_ring(a: &[PointNm], b: &[PointNm]) -> bool {
    let n = a.len();
    let along = |start: usize, step: usize| (0..n).all(|i| a[i] == b[(start + i * step) % n]);
    n == b.len()
        && (0..n)
            .filter(|&start| b[start] == a[0])
            .any(|start| along(start, 1) || along(start, n - 1))
}

/// `ring` as engine points, turned to wind counter-clockwise when `ccw`,
/// clockwise otherwise.
fn wound(ring: &[PointNm], ccw: bool) -> IntContour<i64> {
    let mut points: IntContour<i64> = ring.iter().map(|p| IntPoint::new(p.x, p.y)).collect();
    if (twice_signed_area(ring) > 0) != ccw {
        points.reverse();
    }
    points
}

/// Every point in `a` or in `b`.
pub fn union(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    overlay(a, b, OverlayRule::Union)
}

/// The copper `polygons` hold: each polygon's own area, then the union
/// of them all (#4155). A self-crossing outline comes back as the outline
/// of all it encloses and an area with no copper comes back empty. One
/// polygon whose area has the same rings (any start vertex, either
/// winding) is returned as drawn, its vertex order kept; one with repeated
/// or collinear corners comes back without them.
///
/// One polygon that already is its own copper (plain rings that do not
/// meet, every hole right in the outer ring) is returned as drawn without
/// the area step, which would return it as drawn too (#4267).
pub fn normalised(polygons: Vec<Polygon>) -> Vec<Polygon> {
    if let [one] = polygons.as_slice()
        && crate::simple_region::is_simple_region(one)
    {
        return polygons;
    }
    normalised_by_area(polygons)
}

/// [`normalised`] by the area step alone, for every input.
pub(crate) fn normalised_by_area(polygons: Vec<Polygon>) -> Vec<Polygon> {
    let areas: Vec<Polygon> = polygons.iter().flat_map(area_of).collect();
    let united = match polygons.as_slice() {
        [_] => areas,
        _ => union(&areas, &[]),
    };
    match (polygons.as_slice(), united.as_slice()) {
        ([drawn], [one]) if drawn.has_rings_of(one) => polygons,
        _ => united,
    }
}

/// The copper one drawn polygon holds, as [`normalised`] reads it, for a
/// reader that must keep a plain outline exactly as drawn (#4266): the
/// polygon itself when [`changed_area`] finds it unchanged (a plain
/// outline, collinear corners and all, so files and hit tests built from it
/// do not change), else the pieces [`normalised`] gives (a self-crossing
/// outline as all it encloses; an outline with no area as nothing). Every
/// reader of a drawn copper outline takes it through here, so all read it
/// as the design rule check and the Gerber writer do.
pub fn drawn_or_normalised(polygon: Polygon) -> Vec<Polygon> {
    match changed_area(&polygon) {
        Some(pieces) => pieces,
        None => vec![polygon],
    }
}

/// The pieces [`drawn_or_normalised`] gives for `polygon` when they are not
/// the polygon as drawn; `None` when it keeps the polygon. It is kept when
/// [`normalised`] gives one piece with as many holes, the same area, and
/// no corner the drawn rings lack: a plain outline only loses repeated or
/// collinear corners, while the outline of a crossing ring gains its
/// crossing points, even where its winding-weighted area matches the
/// union's (#4339).
pub fn changed_area(polygon: &Polygon) -> Option<Vec<Polygon>> {
    let pieces = normalised(vec![polygon.clone()]);
    let kept = match pieces.as_slice() {
        [one] => {
            one.holes.len() == polygon.holes.len()
                && one.twice_area() == polygon.twice_area()
                && corners_within(one, polygon)
        }
        _ => false,
    };
    (!kept).then_some(pieces)
}

/// Whether every corner of `piece`'s rings is a corner of `drawn`'s.
fn corners_within(piece: &Polygon, drawn: &Polygon) -> bool {
    let corners = |polygon: &Polygon| -> std::collections::BTreeSet<PointNm> {
        std::iter::once(&polygon.outer)
            .chain(&polygon.holes)
            .flatten()
            .copied()
            .collect()
    };
    corners(piece).is_subset(&corners(drawn))
}

/// The copper one polygon holds: all its outer ring encloses under the
/// non-zero rule, less all its holes enclose, each ring taken as an outer
/// ring on its own. The engine winds a ring by its total area, so in an
/// uneven self-crossing ring the smaller lobe counts -1: kept with the
/// polygon's holes or with other polygons, a hole there would sum to -2
/// and fill, another polygon over it to 0 and leave it bare.
fn area_of(polygon: &Polygon) -> Vec<Polygon> {
    let outer = union(&[Polygon::new(polygon.outer.clone(), Vec::new())], &[]);
    if polygon.holes.is_empty() {
        return outer;
    }
    let holes: Vec<Polygon> = (polygon.holes.iter())
        .map(|hole| Polygon::new(hole.clone(), Vec::new()))
        .collect();
    difference(&outer, &holes)
}

/// The areas `rings` enclose under the non-zero rule, each ring taken as it
/// winds (#4383): a glyph's contours, whose counters wind against their
/// outer ring. A ring of fewer than three points encloses nothing.
pub fn fill_rings(rings: &[Vec<PointNm>]) -> Vec<Polygon> {
    let mut engine = Overlay::<i64>::new(rings.len());
    for ring in rings.iter().filter(|ring| ring.len() >= 3) {
        let contour: IntContour<i64> = ring.iter().map(|p| IntPoint::new(p.x, p.y)).collect();
        let shape: IntShape<i64> = vec![contour];
        engine.add_source(&shape, ShapeType::Subject);
    }
    engine
        .overlay(OverlayRule::Union, FillRule::NonZero)
        .into_iter()
        .map(Polygon::from_shape)
        .collect()
}

/// `polygons` cut into pieces with no hole (#4383): each polygon with a
/// hole is split by the vertical line through the middle of its first
/// hole's span, which opens that hole to both halves, until none is left.
/// What a board string's filled copper is held as, since a copper
/// [`crate::Shape::Polygon`] is one ring.
pub fn hole_free_pieces(polygons: &[Polygon]) -> Vec<Polygon> {
    let mut todo: Vec<Polygon> = polygons.to_vec();
    let mut done = Vec::new();
    // Each split opens at least one hole; the bound only stops a degenerate
    // engine answer from looping.
    let mut budget = 4 * polygons.iter().map(|p| p.holes.len() + 1).sum::<usize>() + 16;
    while let Some(polygon) = todo.pop() {
        let Some(hole) = polygon.holes.first() else {
            done.push(polygon);
            continue;
        };
        let (Some(span), Some(bounds)) = (RectNm::bounding(hole.iter().copied()), polygon.bounds())
        else {
            done.push(Polygon::new(polygon.outer, Vec::new()));
            continue;
        };
        if budget == 0 {
            done.push(Polygon::new(polygon.outer, Vec::new()));
            continue;
        }
        budget -= 1;
        let cut = span.min.x + (span.max.x - span.min.x) / 2;
        let half = |from: i64, to: i64| {
            let (low, high) = (bounds.min.y - 1, bounds.max.y + 1);
            Polygon::new(
                vec![
                    PointNm::new(from, low),
                    PointNm::new(to, low),
                    PointNm::new(to, high),
                    PointNm::new(from, high),
                ],
                Vec::new(),
            )
        };
        let left = half(bounds.min.x - 1, cut);
        let right = half(cut, bounds.max.x + 1);
        let whole = std::slice::from_ref(&polygon);
        todo.extend(intersection(whole, &[left]));
        todo.extend(intersection(whole, &[right]));
    }
    done
}

/// Every point in `a` and not inside `b`.
pub fn difference(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    overlay(a, b, OverlayRule::Difference)
}

/// Every point in both `a` and `b`.
pub fn intersection(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    overlay(a, b, OverlayRule::Intersect)
}

fn overlay(a: &[Polygon], b: &[Polygon], rule: OverlayRule) -> Vec<Polygon> {
    let mut engine = Overlay::<i64>::new(a.len() + b.len());
    for polygon in a {
        engine.add_source(&polygon.to_shape(), ShapeType::Subject);
    }
    for polygon in b {
        engine.add_source(&polygon.to_shape(), ShapeType::Clip);
    }
    engine
        .overlay(rule, FillRule::NonZero)
        .into_iter()
        .map(Polygon::from_shape)
        .collect()
}

/// `polygons` grown by `by` nm on every side (holes shrink), or shrunk for a
/// negative `by`; overlapping results merge. Corners grown outward are
/// rounded with [`OFFSET_ARC_POINTS`] points per turn, each on the true
/// circle, so the rounded edge lies at most [`chord_sag`]`(by)` inside it.
pub fn offset(polygons: &[Polygon], by: i64) -> Vec<Polygon> {
    let shapes: Vec<IntShape<i64>> = polygons.iter().map(Polygon::to_shape).collect();
    // An `Angle` counts a full turn as 2^32.
    let arc = ArcOptions {
        max_step: Angle::from_bits(1 << (32 - OFFSET_ARC_POINTS.trailing_zeros())),
        rotation_precision: 32,
    };
    let style = IntOutlineStyle::new(by).line_join(IntLineJoin::Round(arc));
    // `outline` builds without failing (only its optional range check can
    // refuse), and every board value lies within 1 km, far inside the
    // engine's range.
    shapes
        .outline(&style)
        .unwrap_or_default()
        .into_iter()
        .map(Polygon::from_shape)
        .collect()
}

/// How far a chord of an offset's rounded corner of radius `radius` falls
/// inside the true arc, rounded up to the nm.
pub fn chord_sag(radius: i64) -> i64 {
    let half_step = std::f64::consts::PI / f64::from(OFFSET_ARC_POINTS);
    (radius.max(0) as f64 * (1.0 - half_step.cos())).ceil() as i64
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
