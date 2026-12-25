//! Whether two copper shapes share a point (#2192): the join test the
//! ratsnest uses, so a track across a pad or two overlapping pads count.
//!
//! A disc and a track are a segment with a radius. A rectangle is a convex
//! polygon; a rounded rectangle is its rectangle inset by the corner radius
//! plus that radius, so the test is exact integer nm and agrees with
//! [`Shape::contains`]. A polygon pad (#2242) is its convex pieces.

use crate::rect::RectNm;
use crate::ring_cross::rings_cross;
use crate::shape::{Shape, orientation, segment_distance_bounds, segments_intersect, within};
use crate::shape_polygon::convex_pieces;
use crate::units::PointNm;

/// A shape reduced to what the overlap test needs.
pub(crate) enum Core {
    /// Every point within `radius` of the segment `a`-`b`.
    Stadium { a: PointNm, b: PointNm, radius: i64 },
    /// Every point within `radius` of a convex polygon, corners in order
    /// (radius 0 for a plain rectangle).
    Polygon(Vec<PointNm>, i64),
}

impl Core {
    /// The bounds of its copper; `None` for a polygon of no corner.
    fn bounds(&self) -> Option<RectNm> {
        match self {
            &Core::Stadium { a, b, radius } => Some(RectNm::new(a, b).inflate(radius)),
            Core::Polygon(corners, radius) => {
                RectNm::bounding(corners.iter().copied()).map(|b| b.inflate(*radius))
            }
        }
    }
}

impl Shape {
    /// Whether the two shapes share a point; touching counts.
    pub fn overlaps(&self, other: &Shape) -> bool {
        any_cores_overlap(&self.cores(), &other.cores())
    }

    /// Whether the shape shares a point with the simple polygon `poly`
    /// (corners in order, either winding, convex or not); touching counts.
    /// Each convex piece of the shape (a stadium or a convex polygon) meets
    /// `poly` exactly when an edge of `poly` reaches it, or it lies wholly
    /// inside `poly`, or `poly` lies wholly inside it. Integer nm; no floats
    /// beyond the rotated corners.
    ///
    /// A `poly` with no area (fewer than 3 distinct corners, or all
    /// collinear) is a point or a zero-width segment, like a flat pad: it
    /// meets only what touches that segment, never the plane around it. An
    /// empty `poly` meets nothing.
    pub fn overlaps_polygon(&self, poly: &[PointNm]) -> bool {
        if poly.is_empty() {
            return false;
        }
        if let Some((a, b)) = flat_segment(poly) {
            return self.overlaps(&Shape::Capsule { a, b, radius: 0 });
        }
        self.cores()
            .iter()
            .any(|core| core_meets_polygon(core, poly))
    }

    /// The shape as convex pieces: one for every shape but a polygon that is
    /// not convex, which is its ear-clipped triangles.
    pub(crate) fn cores(&self) -> Vec<Core> {
        match *self {
            Shape::Disc { center, radius } => vec![Core::Stadium {
                a: center,
                b: center,
                radius,
            }],
            Shape::Capsule { a, b, radius } => vec![Core::Stadium { a, b, radius }],
            Shape::Rect { .. } => vec![flat_to_stadium(self.outline(0), 0)],
            Shape::RoundRect {
                center,
                half_w,
                half_h,
                radius,
                rotation_deg,
            } => vec![flat_to_stadium(
                Shape::Rect {
                    center,
                    half_w: half_w - radius,
                    half_h: half_h - radius,
                    rotation_deg,
                }
                .outline(0),
                radius,
            )],
            Shape::Polygon { ref ring, radius } => {
                let pieces = convex_pieces(ring);
                if pieces.is_empty() {
                    return vec![flat_to_stadium(ring.to_vec(), radius)];
                }
                pieces
                    .into_iter()
                    .map(|piece| flat_to_stadium(piece, radius))
                    .collect()
            }
        }
    }
}

/// [`Shape::overlaps`] of two shapes already reduced to their cores.
pub(crate) fn any_cores_overlap(ours: &[Core], theirs: &[Core]) -> bool {
    ours.iter()
        .any(|own| theirs.iter().any(|their| cores_overlap(own, their)))
}

/// Whether two convex pieces share a point; touching counts.
fn cores_overlap(own: &Core, their: &Core) -> bool {
    match (own, their) {
        (
            &Core::Stadium { a, b, radius },
            &Core::Stadium {
                a: c,
                b: d,
                radius: s,
            },
        ) => segment_gap_within(a, b, c, d, radius.max(0) + s.max(0)),
        (&Core::Stadium { a, b, radius }, Core::Polygon(poly, r))
        | (Core::Polygon(poly, r), &Core::Stadium { a, b, radius }) => {
            stadium_meets_polygon(a, b, radius.max(0) + r, poly)
        }
        (Core::Polygon(p, r), Core::Polygon(q, s)) => {
            !(separated(p, q) || separated(q, p)) || {
                // Disjoint convex polygons: the gap runs edge to edge.
                let limit = r + s;
                limit > 0
                    && (0..p.len()).any(|i| {
                        (0..q.len()).any(|j| {
                            segment_gap_within(
                                p[i],
                                p[(i + 1) % p.len()],
                                q[j],
                                q[(j + 1) % q.len()],
                                limit,
                            )
                        })
                    })
            }
        }
    }
}

/// Whether one convex piece meets the simple polygon `poly` (with area).
fn core_meets_polygon(core: &Core, poly: &[PointNm]) -> bool {
    let Some(reach) = core.bounds() else {
        return false;
    };
    // Only an edge whose bounds meet the piece's can be within its radius.
    let edges = (0..poly.len())
        .map(|i| (poly[i], poly[(i + 1) % poly.len()]))
        .filter(|&(c, d)| RectNm::new(c, d).intersects(&reach));
    match core {
        &Core::Stadium { a, b, radius } => {
            point_in_polygon(poly, a)
                || edges
                    .into_iter()
                    .any(|(c, d)| segment_gap_within(a, b, c, d, radius.max(0)))
        }
        Core::Polygon(own, radius) => {
            own.len() >= 3
                && (own.iter().any(|&p| point_in_polygon(poly, p))
                    || inside_convex(own, poly[0])
                    || edges.into_iter().any(|(c, d)| {
                        (0..own.len()).any(|i| {
                            segment_gap_within(own[i], own[(i + 1) % own.len()], c, d, *radius)
                        })
                    }))
        }
    }
}

/// A polygon with no area (a zero-size or zero-width pad) is a point or a
/// segment: the convex tests would read it as containing every point on its
/// line, so it becomes the segment between its two farthest corners.
/// `radius` is how far the copper reaches past `poly`.
fn flat_to_stadium(poly: Vec<PointNm>, radius: i64) -> Core {
    let Some(&first) = poly.first() else {
        return Core::Polygon(poly, radius);
    };
    let far = |from: PointNm| {
        poly.iter()
            .copied()
            .max_by_key(|p| p.distance_sq(from))
            .unwrap_or(from)
    };
    let a = far(first);
    let b = far(a);
    if poly.iter().all(|&p| orientation(a, b, p) == 0) {
        Core::Stadium { a, b, radius }
    } else {
        Core::Polygon(poly, radius)
    }
}

/// Whether segments `a`-`b` and `c`-`d` come within `limit` of each other.
fn segment_gap_within(a: PointNm, b: PointNm, c: PointNm, d: PointNm, limit: i64) -> bool {
    segments_intersect(a, b, c, d)
        || within(segment_distance_bounds(c, d, a).ceil, limit)
        || within(segment_distance_bounds(c, d, b).ceil, limit)
        || within(segment_distance_bounds(a, b, c).ceil, limit)
        || within(segment_distance_bounds(a, b, d).ceil, limit)
}

fn stadium_meets_polygon(a: PointNm, b: PointNm, radius: i64, poly: &[PointNm]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    if inside_convex(poly, a) || inside_convex(poly, b) {
        return true;
    }
    let radius = radius.max(0);
    (0..poly.len()).any(|i| segment_gap_within(a, b, poly[i], poly[(i + 1) % poly.len()], radius))
}

/// The segment a polygon with no area (all corners collinear, or one or two
/// distinct points) collapses to, its two farthest corners; `None` for an
/// empty ring or one with area. A point gives a zero-length segment.
fn flat_segment(poly: &[PointNm]) -> Option<(PointNm, PointNm)> {
    let first = *poly.first()?;
    if (poly.windows(3)).any(|w| orientation(w[0], w[1], w[2]) != 0) {
        // Three corners off one line: found at once in any ring with area.
        return None;
    }
    let far = |from: PointNm| {
        poly.iter()
            .copied()
            .max_by_key(|p| p.distance_sq(from))
            .unwrap_or(from)
    };
    let a = far(first);
    let b = far(a);
    poly.iter()
        .all(|&p| orientation(a, b, p) == 0)
        .then_some((a, b))
}

/// Whether two simple polygons (corners in order, convex or not) share a
/// point; touching counts. Two simple polygons meet exactly when an edge of
/// one meets an edge of the other, or one holds a corner of the other
/// (wholly inside). Integer nm. A ring with no area is the point or
/// zero-width segment it collapses to (see [`Shape::overlaps_polygon`]), so
/// it never "holds" a corner and is never held; an empty ring meets nothing.
pub(crate) fn polygons_meet(a: &[PointNm], b: &[PointNm]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    match (flat_segment(a), flat_segment(b)) {
        (Some((p, q)), Some((r, t))) => segments_intersect(p, q, r, t),
        (Some((p, q)), None) => Shape::Capsule {
            a: p,
            b: q,
            radius: 0,
        }
        .overlaps_polygon(b),
        (None, Some((r, t))) => Shape::Capsule {
            a: r,
            b: t,
            radius: 0,
        }
        .overlaps_polygon(a),
        (None, None) => rings_cross(a, b) || point_in_polygon(a, b[0]) || point_in_polygon(b, a[0]),
    }
}

/// Whether `p` lies in or on a simple polygon (even-odd crossing count).
pub(crate) fn point_in_polygon(poly: &[PointNm], p: PointNm) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > p.y && b.y > p.y) || (a.y < p.y && b.y < p.y) {
            // Wholly above or below `p`: neither under it nor crossed.
            continue;
        }
        if orientation(a, b, p) == 0 && crate::rect::RectNm::new(a, b).contains_point(p) {
            return true;
        }
        if (a.y > p.y) != (b.y > p.y) {
            // The edge crosses the ray from p towards +x when p is left of
            // it: sign of the turn, flipped for a downward edge.
            let left = orientation(a, b, p) > 0;
            if left == (b.y > a.y) {
                inside = !inside;
            }
        }
    }
    inside
}

/// Whether `p` lies in (or on) a convex polygon of either winding.
pub(crate) fn inside_convex(poly: &[PointNm], p: PointNm) -> bool {
    let turns = (0..poly.len()).map(|i| orientation(poly[i], poly[(i + 1) % poly.len()], p));
    let (mut left, mut right) = (false, false);
    for turn in turns {
        left |= turn > 0;
        right |= turn < 0;
    }
    !(left && right)
}

/// Whether an edge normal of `poly` separates it from `other`.
pub(crate) fn separated(poly: &[PointNm], other: &[PointNm]) -> bool {
    (0..poly.len()).any(|i| {
        let edge = poly[(i + 1) % poly.len()].minus(poly[i]);
        let normal = PointNm::new(-edge.y, edge.x);
        if normal == PointNm::ORIGIN {
            return false;
        }
        let span = |pts: &[PointNm]| {
            let dots = pts.iter().map(|p| p.dot(normal));
            (dots.clone().min().unwrap_or(0), dots.max().unwrap_or(0))
        };
        let (a_min, a_max) = span(poly);
        let (b_min, b_max) = span(other);
        a_max < b_min || b_max < a_min
    })
}

#[cfg(test)]
#[path = "shape_overlap_tests.rs"]
mod tests;
