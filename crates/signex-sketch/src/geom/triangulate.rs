//! Polygon triangulation via ear-clipping.
//!
//! Time complexity: `ear_clip` uses a doubly-linked index ring (O(1) removal)
//! and indexes only initially non-convex vertices in a [`PointGrid`] (falling
//! back to a small linear slice when there are at most 16 non-convex vertices,
//! and O(1) when the polygon is convex). With holes pre-merged via the
//! bridge-edge technique, `ear_clip_with_holes` uses `tolerant_clip`.

use super::Point2;
use super::point_grid::PointGrid;
use super::predicates::{Sign, orient2d, signed_area};

fn is_finite(p: &Point2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// Report a skipped polygon: callers get no triangles back and have no error
/// channel, so this log record is how the skip becomes visible.
fn warn_non_finite() {
    tracing::warn!(
        target: "signex::sketch",
        "polygon has a non-finite coordinate; triangulation skipped"
    );
}

/// Triangulate a simple polygon. Returns a list of triangles, each
/// as a triple of indices into the original `polygon` slice.
///
/// Convention:
/// - Input must be a closed simple polygon (no last-equals-first
///   duplicate).
/// - Winding is normalised internally — CW input gets a logical
///   reversal so the ear-detection always sees CCW.
/// - Output triangles are in the input's original index space and
///   in the input's original winding order.
///
/// Returns an empty Vec for fewer than three vertices, or when the
/// polygon is self-intersecting / has collinear vertices that make
/// every candidate degenerate.
pub fn ear_clip(polygon: &[Point2]) -> Vec<[usize; 3]> {
    if polygon.len() < 3 {
        return Vec::new();
    }
    if !polygon.iter().all(is_finite) {
        warn_non_finite();
        return Vec::new();
    }

    // Detect winding so the ear test always operates on CCW.
    let area = signed_area(polygon);
    if area.abs() <= super::predicates::DEFAULT_TOL {
        return Vec::new();
    }
    let ccw = area > 0.0;

    let n = polygon.len();
    // Doubly-linked ring over original indices in CCW order.
    let (mut prev, mut next): (Vec<usize>, Vec<usize>) = if ccw {
        (
            (0..n).map(|i| (i + n - 1) % n).collect(),
            (0..n).map(|i| (i + 1) % n).collect(),
        )
    } else {
        (
            (0..n).map(|i| (i + 1) % n).collect(),
            (0..n).map(|i| (i + n - 1) % n).collect(),
        )
    };
    let mut alive = vec![true; n];
    let mut count = n;

    // Only non-convex vertices can block an ear in a simple polygon, and
    // clipping a strict ear never turns a convex vertex non-convex.
    let non_convex: Vec<usize> = (0..n)
        .filter(|&i| {
            !matches!(
                orient2d(polygon[prev[i]], polygon[i], polygon[next[i]]),
                Sign::Positive
            )
        })
        .collect();
    let blockers = if non_convex.is_empty() {
        BlockerIndex::Empty
    } else if non_convex.len() <= 16 {
        BlockerIndex::Small(non_convex)
    } else {
        BlockerIndex::Grid(PointGrid::new(
            non_convex.into_iter().map(|i| (polygon[i], i)).collect(),
        ))
    };
    let mut last_blocker: Option<usize> = None;

    let mut triangles: Vec<[usize; 3]> = Vec::with_capacity(n.saturating_sub(2));
    let mut cursor = 0usize;

    while count > 3 {
        let mut ear: Option<usize> = None;
        let mut v = cursor;
        for _ in 0..count {
            let i_prev = prev[v];
            let i_next = next[v];
            if is_ear(
                polygon,
                &alive,
                &blockers,
                &mut last_blocker,
                i_prev,
                v,
                i_next,
            ) {
                ear = Some(v);
                break;
            }
            v = i_next;
        }

        match ear {
            Some(i_curr) => {
                let i_prev = prev[i_curr];
                let i_next = next[i_curr];
                if ccw {
                    triangles.push([i_prev, i_curr, i_next]);
                } else {
                    // Mirror back to the input's CW orientation so
                    // each output triangle winds the same way as
                    // the original polygon.
                    triangles.push([i_next, i_curr, i_prev]);
                }
                next[i_prev] = i_next;
                prev[i_next] = i_prev;
                alive[i_curr] = false;
                count -= 1;
                cursor = i_next;
            }
            None => return Vec::new(),
        }
    }

    // Three indices remain — emit the final triangle.
    if count == 3 {
        let i_prev = cursor;
        let i_curr = next[i_prev];
        let i_next = next[i_curr];
        if ccw {
            triangles.push([i_prev, i_curr, i_next]);
        } else {
            triangles.push([i_next, i_curr, i_prev]);
        }
    }

    triangles
}

enum BlockerIndex {
    Empty,
    Small(Vec<usize>),
    Grid(PointGrid<usize>),
}

/// `true` when the triangle at index `(prev, curr, next)` is an ear
/// of the CCW-oriented polygon: convex AND no other polygon vertex
/// lies inside it (edges included — a bridge edge through another remaining
/// vertex collapses the ring, see `ear_clip_partitions_l_shape_area_exactly`
/// — except coincident corner duplicates).
fn is_ear(
    polygon: &[Point2],
    alive: &[bool],
    blockers: &BlockerIndex,
    last_blocker: &mut Option<usize>,
    prev: usize,
    curr: usize,
    next: usize,
) -> bool {
    let a = polygon[prev];
    let b = polygon[curr];
    let c = polygon[next];
    if !matches!(orient2d(a, b, c), Sign::Positive) {
        return false;
    }
    let blocks = |q: usize| -> bool {
        if !alive[q] || q == prev || q == curr || q == next {
            return false;
        }
        let p = polygon[q];
        if p == a || p == b || p == c {
            return false;
        }
        point_in_triangle(p, a, b, c)
    };
    match blockers {
        BlockerIndex::Empty => true,
        BlockerIndex::Small(verts) => !verts.iter().copied().any(blocks),
        BlockerIndex::Grid(grid) => {
            if let Some(q) = *last_blocker
                && blocks(q)
            {
                return false;
            }
            if let Some(&q) = grid.query_triangle([a, b, c]).find(|&&q| blocks(q)) {
                *last_blocker = Some(q);
                return false;
            }
            true
        }
    }
}

/// Whether `p` lies inside the triangle `a,b,c`, OR exactly on one of its
/// edges/their infinite extension. Uses three orientation predicates: `p` is
/// strictly OUTSIDE only when it falls on opposite sides of at least two of
/// the triangle's edges (one `Positive`, one `Negative`) — anything else
/// (all one sign, or one/more `Sign::Zero` alongside a single consistent
/// sign) counts as blocking.
///
/// A point exactly on an edge is intentionally NOT treated as "outside"
/// here (unlike the classic strict-interior test), because when `p` is some
/// OTHER remaining polygon vertex rather than one of `a`/`b`/`c` themselves,
/// clipping this ear would create a new bridge edge running exactly through
/// `p` — collapsing the remaining ring into a self-intersecting polygon
/// (zero or negative net area) instead of a simple one. The caller already
/// excludes the ear's own three corners from this check, so every point
/// tested here is a genuinely different vertex.
fn point_in_triangle(p: Point2, a: Point2, b: Point2, c: Point2) -> bool {
    let s_ab = orient2d(a, b, p);
    let s_bc = orient2d(b, c, p);
    let s_ca = orient2d(c, a, p);
    let has_negative = matches!(s_ab, Sign::Negative)
        || matches!(s_bc, Sign::Negative)
        || matches!(s_ca, Sign::Negative);
    let has_positive = matches!(s_ab, Sign::Positive)
        || matches!(s_bc, Sign::Positive)
        || matches!(s_ca, Sign::Positive);
    !(has_negative && has_positive)
}

/// Triangulate an outer polygon with optional hole rings. Each
/// hole is bridged to the outer ring via a "cut" edge connecting
/// the hole's rightmost vertex to a ring vertex visible along a +x
/// ray (holes bridged in descending rightmost-x order); the merged
/// ring is then clipped by a clipper that tolerates the collinear
/// and coincident vertices the bridges leave behind.
///
/// Output triangle indices reference the returned merged ring (the outer
/// ring with each hole spliced in at its bridge), not the input arrays. Hole rings should wind opposite
/// to the outer ring (CCW outer + CW holes by convention) but
/// the implementation normalises before merging.
pub fn ear_clip_with_holes(
    outer: &[Point2],
    holes: &[Vec<Point2>],
) -> (Vec<Point2>, Vec<[usize; 3]>) {
    if outer.len() < 3 {
        return (Vec::new(), Vec::new());
    }
    // A NaN or infinite coordinate has no place in the bridging or the
    // spatial indexes; there is no polygon to fill, so produce no triangles.
    if !outer.iter().chain(holes.iter().flatten()).all(is_finite) {
        warn_non_finite();
        return (Vec::new(), Vec::new());
    }
    if holes.is_empty() {
        return (outer.to_vec(), ear_clip(outer));
    }
    // Normalise outer to CCW so the hole-bridge math has a
    // consistent winding to fight against.
    let outer_area = signed_area(outer);
    let outer_pts: Vec<Point2> = if outer_area >= 0.0 {
        outer.to_vec()
    } else {
        outer.iter().rev().copied().collect()
    };

    // Each hole gets normalised to CW for bridging (so it walks
    // OPPOSITE to the outer when the bridge stitches them
    // together).
    let mut hole_pts: Vec<Vec<Point2>> = Vec::with_capacity(holes.len());
    for h in holes {
        if h.len() < 3 {
            continue;
        }
        let area = signed_area(h);
        let pts: Vec<Point2> = if area <= 0.0 {
            h.clone()
        } else {
            h.iter().rev().copied().collect()
        };
        hole_pts.push(pts);
    }

    // Bridge the holes in descending rightmost-x order and clip the merged
    // ring with the degeneracy-tolerant clipper (see `holes`).
    let merged = super::holes::merge_holes(outer_pts, hole_pts);
    let triangles = super::tolerant_clip::clip_ears_tolerant(&merged);
    (merged, triangles)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2 {
        Point2::new(x, y)
    }

    #[test]
    fn non_finite_coordinates_give_no_triangles() {
        let square = vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
        let hole = vec![p(4.0, 4.0), p(4.0, 6.0), p(6.0, 6.0), p(6.0, 4.0)];
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut in_hole = hole.clone();
            in_hole[1].y = bad;
            assert!(ear_clip_with_holes(&square, &[in_hole]).1.is_empty());
            let mut in_outer = square.clone();
            in_outer[2].x = bad;
            assert!(
                ear_clip_with_holes(&in_outer, std::slice::from_ref(&hole))
                    .1
                    .is_empty()
            );
        }
        assert!(!ear_clip_with_holes(&square, &[hole]).1.is_empty());
        // No holes: the plain clipper path refuses too.
        let mut bad = square.clone();
        bad[1].x = f64::NAN;
        assert!(ear_clip_with_holes(&bad, &[]).1.is_empty());
        assert!(ear_clip(&bad).is_empty());
    }

    #[test]
    fn empty_polygon_no_triangles() {
        assert!(ear_clip(&[]).is_empty());
    }

    #[test]
    fn two_vertex_polygon_no_triangles() {
        assert!(ear_clip(&[p(0.0, 0.0), p(1.0, 0.0)]).is_empty());
    }

    #[test]
    fn triangle_emits_one_triangle() {
        let pts = [p(0.0, 0.0), p(1.0, 0.0), p(0.0, 1.0)];
        let tris = ear_clip(&pts);
        assert_eq!(tris.len(), 1);
        assert_eq!(tris[0], [0, 1, 2]);
    }

    #[test]
    fn convex_quad_emits_two_triangles() {
        let pts = [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)];
        let tris = ear_clip(&pts);
        assert_eq!(tris.len(), 2);
    }

    #[test]
    fn convex_quad_cw_winding_still_works() {
        let pts = [p(0.0, 0.0), p(0.0, 1.0), p(1.0, 1.0), p(1.0, 0.0)];
        let tris = ear_clip(&pts);
        assert_eq!(tris.len(), 2);
    }

    #[test]
    fn concave_l_shape() {
        // L-shaped polygon: 6 vertices, 4 triangles expected.
        //   (0,0) - (2,0) - (2,1) - (1,1) - (1,2) - (0,2)
        let pts = [
            p(0.0, 0.0),
            p(2.0, 0.0),
            p(2.0, 1.0),
            p(1.0, 1.0),
            p(1.0, 2.0),
            p(0.0, 2.0),
        ];
        let tris = ear_clip(&pts);
        assert_eq!(tris.len(), 4, "L-shape should triangulate into 4 tris");
    }

    /// Regression: on this exact L-shape, the first ear-clip (removing
    /// vertex 0) creates a bridge edge from vertex 5 to vertex 1 that passes
    /// exactly through vertex 3 — `(0,2)` to `(2,0)` is the line `x+y=2`,
    /// and vertex 3 is `(1,1)`. A point-in-triangle test that treats
    /// boundary hits as "outside" for vertices other than the ear's own
    /// corners approves the next ear (removing vertex 1) anyway, because
    /// vertex 3 is exactly ON that bridge edge rather than strictly inside
    /// the candidate triangle. The result: the remaining ring collapses to
    /// zero net area (self-intersecting) instead of a simple quad, so two
    /// of the emitted "triangles" overlap with opposite winding rather than
    /// partitioning the polygon. Every triangle's contribution to the
    /// total area must sum to exactly the polygon's own area — the bug
    /// this pins produced 4.0 instead of the correct 3.0.
    #[test]
    fn ear_clip_partitions_l_shape_area_exactly() {
        let pts = [
            p(0.0, 0.0),
            p(2.0, 0.0),
            p(2.0, 1.0),
            p(1.0, 1.0),
            p(1.0, 2.0),
            p(0.0, 2.0),
        ];
        let tris = ear_clip(&pts);
        assert_eq!(tris.len(), 4);

        let total_area: f64 = tris
            .iter()
            .map(|&[a, b, c]| {
                let (a, b, c) = (pts[a], pts[b], pts[c]);
                ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0
            })
            .sum();

        assert!(
            (total_area - 3.0).abs() < 1e-9,
            "L-shape area is 3.0 (2x2 square minus a 1x1 notch), got {total_area}"
        );
    }

    #[test]
    fn convex_pentagon_emits_three_triangles() {
        let pts: Vec<Point2> = (0..5)
            .map(|i| {
                let t = i as f64 / 5.0 * std::f64::consts::TAU + std::f64::consts::FRAC_PI_2;
                Point2::new(t.cos(), t.sin())
            })
            .collect();
        let tris = ear_clip(&pts);
        assert_eq!(tris.len(), 3);
    }

    #[test]
    fn degenerate_zero_area_returns_empty() {
        // Three colinear points — area = 0.
        let pts = [p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0)];
        let tris = ear_clip(&pts);
        assert!(tris.is_empty());
    }

    #[test]
    fn ear_clip_with_holes_no_holes_falls_through() {
        let sq = vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)];
        let (merged, tris) = ear_clip_with_holes(&sq, &[]);
        assert_eq!(merged.len(), 4);
        assert_eq!(tris.len(), 2);
    }

    #[test]
    fn ear_clip_with_one_hole_emits_more_triangles() {
        // Outer square 4x4, hole square 1x1 in the middle. Expected
        // triangle count: outer minus hole has area 15, but the
        // triangulation count is just (n-2) where n is the merged
        // vertex count after bridging.
        let outer = vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)];
        let hole = vec![p(1.0, 1.0), p(1.0, 3.0), p(3.0, 3.0), p(3.0, 1.0)]; // CW
        let (merged, tris) = ear_clip_with_holes(&outer, &[hole]);
        // 4 outer + 4 hole + 2 bridge duplicates = 10 vertices.
        assert_eq!(merged.len(), 10);
        // n=10 → 8 triangles.
        assert_eq!(tris.len(), 8);
    }

    #[test]
    fn hole_bridge_skips_nearest_outer_vertex_hidden_behind_a_wall() {
        // C-shaped outer (open to the right) with a tooth hanging into the
        // gap. The hole sits in the bottom arm; the tooth tip (6.5, 3) is the
        // plain nearest outer vertex to the hole's rightmost vertex but lies
        // across the arm's top wall (y = 2), so a bridge to it crosses an
        // outer edge. The bridge must go to a visible vertex instead.
        let outer = vec![
            p(0.0, 0.0),
            p(10.0, 0.0),
            p(10.0, 2.0),
            p(2.0, 2.0),
            p(2.0, 5.0),
            p(6.0, 5.0),
            p(6.5, 3.0),
            p(7.0, 5.0),
            p(10.0, 5.0),
            p(10.0, 7.0),
            p(0.0, 7.0),
        ];
        let hole = vec![p(5.0, 0.5), p(6.5, 0.5), p(6.5, 1.5), p(5.0, 1.5)];
        let (merged, tris) = ear_clip_with_holes(&outer, std::slice::from_ref(&hole));

        let expected = signed_area(&outer).abs() - signed_area(&hole).abs();
        let total: f64 = tris
            .iter()
            .map(|&[a, b, c]| signed_area(&[merged[a], merged[b], merged[c]]).abs())
            .sum();
        assert!(
            (total - expected).abs() <= expected * 1e-9,
            "triangle area {total}, want {expected}"
        );
        for &[a, b, c] in &tris {
            let m = Point2::new(
                (merged[a].x + merged[b].x + merged[c].x) / 3.0,
                (merged[a].y + merged[b].y + merged[c].y) / 3.0,
            );
            assert!(
                crate::geom::point_in_polygon(m, &outer),
                "centroid {m:?} outside outer"
            );
            assert!(
                !crate::geom::point_in_polygon(m, &hole),
                "centroid {m:?} inside hole"
            );
        }
    }

    fn count_non_convex(pts: &[Point2]) -> usize {
        let n = pts.len();
        let ccw = signed_area(pts) > 0.0;
        (0..n)
            .filter(|&i| {
                let (prev, next) = if ccw {
                    ((i + n - 1) % n, (i + 1) % n)
                } else {
                    ((i + 1) % n, (i + n - 1) % n)
                };
                !matches!(orient2d(pts[prev], pts[i], pts[next]), Sign::Positive)
            })
            .count()
    }

    fn assert_valid_partition(pts: &[Point2], tris: &[[usize; 3]]) {
        assert_eq!(tris.len(), pts.len() - 2);
        let expected = signed_area(pts);
        let want_sign = if expected > 0.0 {
            Sign::Positive
        } else {
            Sign::Negative
        };
        let mut total = 0.0;
        for &[a, b, c] in tris {
            assert_eq!(
                orient2d(pts[a], pts[b], pts[c]),
                want_sign,
                "triangle [{a}, {b}, {c}] has wrong orientation"
            );
            total += signed_area(&[pts[a], pts[b], pts[c]]);
        }
        assert!(
            (total - expected).abs() <= expected.abs() * 1e-9,
            "triangle area sum {total}, want {expected}"
        );
    }

    #[test]
    fn ear_clip_grid_gear_and_comb_partition_area_in_both_windings() {
        // 64-vertex gear (32 reflex vertices) exercises BlockerIndex::Grid.
        let n_gear = 64usize;
        let gear: Vec<Point2> = (0..n_gear)
            .map(|i| {
                let theta = std::f64::consts::TAU * (i as f64) / (n_gear as f64);
                let r = if i % 2 == 0 { 10.0 } else { 6.0 };
                p(r * theta.cos(), r * theta.sin())
            })
            .collect();
        assert!(count_non_convex(&gear) > 16);
        assert_valid_partition(&gear, &ear_clip(&gear));
        let gear_cw: Vec<Point2> = gear.iter().copied().rev().collect();
        assert_valid_partition(&gear_cw, &ear_clip(&gear_cw));

        // 20-tooth comb (20 reflex valleys) exercises BlockerIndex::Grid and
        // repeated blocker lookups across adjacent ear candidates.
        let teeth = 20usize;
        let mut comb = Vec::with_capacity(2 * teeth + 3);
        comb.push(p(0.0, 0.0));
        comb.push(p((2 * teeth) as f64, 0.0));
        for i in (0..=teeth).rev() {
            let x = (2 * i) as f64;
            comb.push(p(x, 4.0));
            if i > 0 {
                comb.push(p(x - 1.0, 1.0));
            }
        }
        assert!(count_non_convex(&comb) > 16);
        assert_valid_partition(&comb, &ear_clip(&comb));
        let comb_cw: Vec<Point2> = comb.iter().copied().rev().collect();
        assert_valid_partition(&comb_cw, &ear_clip(&comb_cw));
    }

    #[test]
    fn ear_clip_grid_collinear_comb_blocks_on_edge_vertices() {
        // Axis-aligned comb with 20 notches whose inner corners all lie on
        // y = 2 and whose diagonal from (0, 0) to (4, 4) passes directly
        // through inner corner (2, 2), exercising strict on-edge blocking on
        // the BlockerIndex::Grid branch.
        let notches = 20usize;
        let mut pts = Vec::with_capacity(4 * notches + 4);
        pts.push(p(0.0, 0.0));
        pts.push(p((4 * notches + 2) as f64, 0.0));
        pts.push(p((4 * notches + 2) as f64, 4.0));
        for i in (0..notches).rev() {
            let x_right = (4 * i + 4) as f64;
            let x_left = (4 * i + 2) as f64;
            pts.push(p(x_right, 4.0));
            pts.push(p(x_right, 2.0));
            pts.push(p(x_left, 2.0));
            pts.push(p(x_left, 4.0));
        }
        pts.push(p(0.0, 4.0));

        assert!(count_non_convex(&pts) > 16);
        assert_valid_partition(&pts, &ear_clip(&pts));
    }
}
