//! The polygon pad shape (#2242): a trapezoid or a custom outline as a
//! simple counter-clockwise ring, and the convex pieces the overlap and gap
//! tests read it as.

use std::sync::Arc;

use crate::rect::RectNm;
use crate::region::{Polygon as Area, chord_sag, intersection, normalised, offset};
use crate::shape::{orientation, segments_intersect};
use crate::shape_overlap::inside_convex;
use crate::units::PointNm;

/// `corners` as a counter-clockwise ring, whichever way they wind.
pub fn ccw_ring(mut corners: Vec<PointNm>) -> Arc<[PointNm]> {
    let n = corners.len();
    let twice_area: i128 = (0..n).map(|i| corners[i].cross(corners[(i + 1) % n])).sum();
    if twice_area < 0 {
        corners.reverse();
    }
    corners.into()
}

/// A ring holding every point within `radius` of the polygon `ring`: the
/// ring itself for radius 0, else its outward offset grown by the chord sag
/// of the offset's arcs and 2 nm for rounding, so a clearance cut with it
/// never comes closer than the true shape allows.
pub(crate) fn polygon_covering_ring(ring: &[PointNm], radius: i64) -> Vec<PointNm> {
    if radius <= 0 {
        return ring.to_vec();
    }
    let by = radius + chord_sag(radius) + 2;
    offset(&[Area::new(ring.to_vec(), Vec::new())], by)
        .into_iter()
        .max_by_key(Area::twice_area)
        .map(|area| area.outer)
        .unwrap_or_else(|| ring.to_vec())
}

/// The convex pieces of a counter-clockwise ring: the ring itself when it
/// is convex, else the triangles of an ear clipping. Integer nm, so the
/// pieces cover the ring exactly. Empty for a ring with no area. A ring
/// that crosses or touches itself (a bowtie, #4404; a filled logo's window
/// joined to its outline by a bridge) is first cut by the area it encloses,
/// see [`bridged_pieces`], whatever its size.
pub(crate) fn convex_pieces(ring: &[PointNm]) -> Vec<Vec<PointNm>> {
    let pts = cleaned(ring);
    if pts.len() < 3 {
        return Vec::new();
    }
    // O(n) first, so a convex ring never pays the O(n^2) crossing test.
    if turns_once_left(&pts) {
        return vec![pts];
    }
    if crosses_itself(&pts)
        && let Some(pieces) = bridged_pieces(&pts)
    {
        return pieces;
    }
    // A crossing ring bridged_pieces cannot cut goes to ear clipping. Where
    // that gives up it can leave area out (docs/architecture/pcb-drc.md).
    simple_pieces(pts)
}

/// Whether the ring is simple and convex: every corner turns left and the
/// edges turn round once. A ring whose corners all turn left but that winds
/// round more than once (a pentagram) crosses itself; its edge direction
/// then changes the sign of its x part more than twice.
fn turns_once_left(pts: &[PointNm]) -> bool {
    if !is_convex(pts) {
        return false;
    }
    let n = pts.len();
    let signs = (0..n)
        .map(|i| (pts[(i + 1) % n].x - pts[i].x).signum())
        .filter(|&s| s != 0);
    let mut changes = 0;
    let mut first = None;
    let mut last = None;
    for s in signs {
        if first.is_none() {
            first = Some(s);
        }
        if last.is_some_and(|l| l != s) {
            changes += 1;
        }
        last = Some(s);
    }
    if first.is_some() && first != last {
        changes += 1;
    }
    changes <= 2
}

/// Whether two edges of the ring that do not share a corner meet: the ring
/// crosses or touches itself, so its ear clipping would cover area it does
/// not enclose (a bowtie's clipped triangles fill the gap between its
/// lobes, #4404).
fn crosses_itself(pts: &[PointNm]) -> bool {
    let n = pts.len();
    let edge = |k: usize| (pts[k], pts[(k + 1) % n]);
    (0..n).any(|i| {
        ((i + 2)..n).filter(|&j| !(i == 0 && j == n - 1)).any(|j| {
            let ((a, b), (c, d)) = (edge(i), edge(j));
            segments_intersect(a, b, c, d)
        })
    })
}

/// The convex pieces of a counter-clockwise ring read as simple (a crossing
/// ring only when [`bridged_pieces`] cannot cut it) with no straight
/// corners: the ring itself when convex, else its ear clipping.
fn simple_pieces(pts: Vec<PointNm>) -> Vec<Vec<PointNm>> {
    if is_convex(&pts) {
        return vec![pts];
    }
    // A repeated corner makes the ring touch itself, so bridged_pieces has
    // already been tried and could not cut it.
    if has_repeated_corner(&pts) {
        return ear_clipped(pts).0;
    }
    let (pieces, every_ear) = ear_clipped(pts.clone());
    if every_ear {
        return pieces;
    }
    bridged_pieces(&pts).unwrap_or_else(|| ear_clipped(pts).0)
}

/// `ring` without repeated corners, a repeated closing corner or corners
/// that lie straight between their neighbours.
fn cleaned(ring: &[PointNm]) -> Vec<PointNm> {
    let mut pts: Vec<PointNm> = ring.to_vec();
    pts.dedup();
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    drop_straight_corners(&mut pts);
    pts
}

/// Whether a corner of the ring comes twice: the ring touches itself there.
fn has_repeated_corner(pts: &[PointNm]) -> bool {
    let mut sorted = pts.to_vec();
    sorted.sort_unstable();
    sorted.windows(2).any(|w| w[0] == w[1])
}

/// The triangles of an ear clipping of a counter-clockwise ring with no
/// straight corners, and whether every corner found an ear. Only a ring
/// that touches itself runs out of ears; the rest is then kept whole, the
/// last piece, rather than lose its area.
fn ear_clipped(mut pts: Vec<PointNm>) -> (Vec<Vec<PointNm>>, bool) {
    let mut pieces = Vec::with_capacity(pts.len().saturating_sub(2));
    let mut every_ear = true;
    while pts.len() > 3 {
        let n = pts.len();
        let Some(i) = (0..n).find(|&i| is_ear(&pts, i)) else {
            every_ear = false;
            break;
        };
        pieces.push(vec![pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]]);
        pts.remove(i);
        drop_straight_corners(&mut pts);
    }
    if pts.len() >= 3 {
        pieces.push(pts);
    }
    (pieces, every_ear)
}

/// The convex pieces of a ring that crosses or touches itself. The area
/// it encloses (non-zero rule, so a bridge walked both ways encloses
/// nothing) is read as outlines with holes; each area with a hole is cut in two by an
/// upright line through the hole's middle, which opens that hole into a
/// notch, until no area has a hole. The simple outlines left are ear
/// clipped. `None` when a hole is too thin to cut through.
fn bridged_pieces(pts: &[PointNm]) -> Option<Vec<Vec<PointNm>>> {
    let mut todo = normalised(vec![Area::new(pts.to_vec(), Vec::new())]);
    let mut simple: Vec<Vec<PointNm>> = Vec::new();
    // Each cut opens at least one hole; the bound only guards the loop.
    let mut cuts_left = 4 * todo.iter().map(|a| a.holes.len() + 1).sum::<usize>();
    while let Some(area) = todo.pop() {
        let Some(hole) = area.holes.first() else {
            simple.push(area.outer);
            continue;
        };
        let (hole_box, outer_box) = (
            RectNm::bounding(hole.iter().copied())?,
            RectNm::bounding(area.outer.iter().copied())?.inflate(1),
        );
        let x = hole_box.min.x + (hole_box.max.x - hole_box.min.x) / 2;
        if x <= hole_box.min.x || cuts_left == 0 {
            return None;
        }
        cuts_left -= 1;
        let side = |from: i64, to: i64| {
            let (lo, hi) = (outer_box.min.y, outer_box.max.y);
            let corners = [(from, lo), (to, lo), (to, hi), (from, hi)];
            let ring = corners.map(|(cx, cy)| PointNm::new(cx, cy)).to_vec();
            Area::new(ring, Vec::new())
        };
        let whole = [area];
        todo.extend(intersection(&whole, &[side(outer_box.min.x, x)]));
        todo.extend(intersection(&whole, &[side(x, outer_box.max.x)]));
    }
    let mut pieces = Vec::new();
    for outer in simple {
        let pts = cleaned(&ccw_ring(outer));
        if pts.len() < 3 {
            continue;
        }
        if is_convex(&pts) {
            pieces.push(pts);
        } else {
            pieces.extend(ear_clipped(pts).0);
        }
    }
    Some(pieces)
}

/// Remove corners that lie straight between their neighbours.
fn drop_straight_corners(pts: &mut Vec<PointNm>) {
    while pts.len() >= 3 {
        let n = pts.len();
        let straight =
            (0..n).find(|&i| orientation(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]) == 0);
        match straight {
            Some(i) => {
                pts.remove(i);
            }
            None => break,
        }
    }
}

fn is_convex(pts: &[PointNm]) -> bool {
    let n = pts.len();
    (0..n).all(|i| orientation(pts[i], pts[(i + 1) % n], pts[(i + 2) % n]) >= 0)
}

/// Whether corner `i` of a counter-clockwise ring is an ear: it turns left
/// and no other corner lies in or on the triangle it cuts off.
fn is_ear(pts: &[PointNm], i: usize) -> bool {
    let n = pts.len();
    let (prev, next) = ((i + n - 1) % n, (i + 1) % n);
    let triangle = [pts[prev], pts[i], pts[next]];
    orientation(triangle[0], triangle[1], triangle[2]) > 0
        && (0..n)
            .filter(|&j| j != prev && j != i && j != next)
            // A second visit to one of the triangle's own corners (a corner
            // on the ring's own edge) does not block the ear.
            .all(|j| triangle.contains(&pts[j]) || !inside_convex(&triangle, pts[j]))
}

#[cfg(test)]
#[path = "shape_polygon_tests.rs"]
mod tests;
