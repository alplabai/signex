//! Whether one drawn polygon already is the copper it holds (#4267): then
//! [`normalised`](crate::region::normalised) hands it back as drawn without
//! running the area step, which for a hatched pour (one region with
//! thousands of holes) took most of the Gerber writer's time. The polygon
//! qualifies only when every ring is plain, no two rings meet and every
//! hole sits directly in the outer ring; anything else takes the area step
//! as before. All maths is exact integer maths.

use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::{orientation, segments_intersect};
use crate::shape_overlap::point_in_polygon;
use crate::units::{MAX_ABS_NM, PointNm};

/// Most edges one grid cell may hold before the check gives up and the
/// area step decides: the pair test inside a cell is quadratic.
const MAX_EDGES_PER_CELL: usize = 256;

/// Most grid cells along either axis, so a cell number always fits.
const MAX_CELLS_PER_AXIS: i64 = 1 << 20;

/// Whether `polygon` is already the copper it holds, so the area step
/// would give it back as drawn:
/// - every ring has at least three corners within [`MAX_ABS_NM`], and no
///   corner repeats the one before it or lies on the line through its
///   neighbours;
/// - no two edges cross or touch, but the two edges at each corner;
/// - every hole lies inside the outer ring and inside no other hole.
///
/// `false` also when the check would cost more than it saves (a crowded
/// grid cell); the caller then takes the area step.
pub(crate) fn is_simple_region(polygon: &Polygon) -> bool {
    let rings: Vec<&[PointNm]> = std::iter::once(polygon.outer.as_slice())
        .chain(polygon.holes.iter().map(Vec::as_slice))
        .collect();
    if !rings.iter().all(|ring| has_plain_corners(ring)) {
        return false;
    }
    let edges = edges_of(&rings);
    let Some(grid) = Grid::of_edges(&edges) else {
        return false;
    };
    no_edges_meet(&rings, &edges, &grid) && holes_sit_in_the_outer_ring(&rings, &edges, &grid)
}

/// At least three corners, each within range, none repeating its
/// predecessor or on the line through its neighbours.
fn has_plain_corners(ring: &[PointNm]) -> bool {
    let n = ring.len();
    let limit = MAX_ABS_NM.unsigned_abs();
    let in_range = |p: &PointNm| p.x.unsigned_abs() <= limit && p.y.unsigned_abs() <= limit;
    n >= 3
        && ring.iter().all(in_range)
        && (0..n).all(|i| orientation(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]) != 0)
}

/// One edge of a ring: from corner `index` to the next.
#[derive(Debug, Clone, Copy)]
struct Edge {
    ring: usize,
    index: usize,
    a: PointNm,
    b: PointNm,
}

impl Edge {
    fn bounds(&self) -> RectNm {
        RectNm::new(self.a, self.b)
    }
}

fn edges_of(rings: &[&[PointNm]]) -> Vec<Edge> {
    let mut edges = Vec::with_capacity(rings.iter().map(|ring| ring.len()).sum());
    for (ring, corners) in rings.iter().enumerate() {
        for index in 0..corners.len() {
            let (a, b) = (corners[index], corners[(index + 1) % corners.len()]);
            edges.push(Edge { ring, index, a, b });
        }
    }
    edges
}

/// A uniform grid over the edges' bounds: each edge listed in every cell
/// its bounds cover, sorted by cell.
struct Grid {
    cell: i64,
    origin: PointNm,
    /// `(cell key, edge)`, sorted.
    entries: Vec<(u64, usize)>,
}

impl Grid {
    /// The grid for `edges`, cells twice the median edge extent (larger
    /// when the edges spread over more than [`MAX_CELLS_PER_AXIS`] such
    /// cells); `None` when listing them would take far more entries than
    /// edges.
    fn of_edges(edges: &[Edge]) -> Option<Grid> {
        let all = RectNm::bounding(edges.iter().flat_map(|e| [e.a, e.b]))?;
        let mut extents: Vec<i64> = (edges.iter())
            .map(|e| (e.bounds().width()).max(e.bounds().height()))
            .collect();
        let middle = extents.len() / 2;
        let (_, median, _) = extents.select_nth_unstable(middle);
        let spread = all.width().max(all.height());
        let cell = (median.saturating_mul(2))
            .max(spread / MAX_CELLS_PER_AXIS + 1)
            .max(1);
        let mut grid = Grid {
            cell,
            origin: all.min,
            entries: Vec::new(),
        };
        let wanted: u128 = edges.iter().map(|e| grid.cells_covered(e.bounds())).sum();
        if wanted > entry_budget(edges.len()) {
            return None;
        }
        grid.entries.reserve(usize::try_from(wanted).ok()?);
        for (i, e) in edges.iter().enumerate() {
            let keys = grid.keys_of(e.bounds());
            grid.entries.extend(keys.map(|k| (k, i)));
        }
        grid.entries.sort_unstable();
        Some(grid)
    }

    /// The cell `p` lies in, counted from the grid's origin. Every point
    /// the check asks about lies within the grid's bounds, so both counts
    /// stay below [`MAX_CELLS_PER_AXIS`].
    fn cell_of(&self, p: PointNm) -> (u32, u32) {
        let along =
            |v: i64, from: i64| u32::try_from((v - from).div_euclid(self.cell)).unwrap_or(u32::MAX);
        (along(p.x, self.origin.x), along(p.y, self.origin.y))
    }

    fn cells_covered(&self, rect: RectNm) -> u128 {
        let ((x0, y0), (x1, y1)) = (self.cell_of(rect.min), self.cell_of(rect.max));
        span(x0, x1) * span(y0, y1)
    }

    /// The keys of every cell `rect` covers.
    fn keys_of(&self, rect: RectNm) -> impl Iterator<Item = u64> + use<> {
        let ((x0, y0), (x1, y1)) = (self.cell_of(rect.min), self.cell_of(rect.max));
        (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| key(x, y)))
    }
}

/// Most grid entries worth listing for `items` edges or corners.
fn entry_budget(items: usize) -> u128 {
    u128::try_from(items)
        .unwrap_or(u128::MAX)
        .saturating_mul(16)
        .saturating_add(4096)
}

/// How many cells `from..=to` counts.
fn span(from: u32, to: u32) -> u128 {
    u128::from(to) - u128::from(from) + 1
}

fn key(x: u32, y: u32) -> u64 {
    (u64::from(x) << 32) | u64::from(y)
}

/// The runs of `entries` that share one cell.
fn cells(entries: &[(u64, usize)]) -> impl Iterator<Item = (u64, &[(u64, usize)])> {
    let mut rest = entries;
    std::iter::from_fn(move || {
        let &(cell, _) = rest.first()?;
        let end = rest.partition_point(|&(k, _)| k == cell);
        let (run, after) = rest.split_at(end);
        rest = after;
        Some((cell, run))
    })
}

/// Whether no two edges cross or touch, but neighbours at their corner.
/// Each pair is tested once, in the cell holding the low corner of where
/// their bounds overlap; both edges are listed there.
fn no_edges_meet(rings: &[&[PointNm]], edges: &[Edge], grid: &Grid) -> bool {
    for (cell, run) in cells(&grid.entries) {
        if run.len() > MAX_EDGES_PER_CELL {
            return false;
        }
        for (k, &(_, i)) in run.iter().enumerate() {
            for &(_, j) in &run[k + 1..] {
                let (e, f) = (edges[i], edges[j]);
                let (eb, fb) = (e.bounds(), f.bounds());
                if !eb.intersects(&fb) || are_neighbours(rings, e, f) {
                    continue;
                }
                let low = PointNm::new(eb.min.x.max(fb.min.x), eb.min.y.max(fb.min.y));
                let (x, y) = grid.cell_of(low);
                if key(x, y) == cell && segments_intersect(e.a, e.b, f.a, f.b) {
                    return false;
                }
            }
        }
    }
    true
}

/// Whether `e` and `f` are the two edges at one corner of a ring. With no
/// corner on the line through its neighbours they share only that corner.
fn are_neighbours(rings: &[&[PointNm]], e: Edge, f: Edge) -> bool {
    let n = rings[e.ring].len();
    e.ring == f.ring && ((e.index + 1) % n == f.index || (f.index + 1) % n == e.index)
}

/// Whether every hole lies inside the outer ring and in no other hole. No
/// two rings meet, so one corner of a hole tells where all of it lies. A
/// ray from it to the right crosses a ring holding it an odd number of
/// times. Only the edges a ray can meet are tested: the outer ring's in
/// the corner's grid row, and the holes whose bounds hold the corner.
fn holes_sit_in_the_outer_ring(rings: &[&[PointNm]], edges: &[Edge], grid: &Grid) -> bool {
    if rings.len() == 1 {
        return true;
    }
    let outer_edges = &edges[..rings[0].len()];
    let mut rows: Vec<(u32, usize)> = Vec::new();
    for (i, e) in outer_edges.iter().enumerate() {
        let bounds = e.bounds();
        let (_, y0) = grid.cell_of(bounds.min);
        let (_, y1) = grid.cell_of(bounds.max);
        rows.extend((y0..=y1).map(|row| (row, i)));
    }
    rows.sort_unstable();
    let Some(hole_boxes) = HoleBoxes::of(rings, grid) else {
        return false;
    };
    (1..rings.len()).all(|h| {
        let corner = rings[h][0];
        let (_, row) = grid.cell_of(corner);
        let from = rows.partition_point(|&(r, _)| r < row);
        let to = rows.partition_point(|&(r, _)| r <= row);
        let outer_hits = (rows[from..to].iter())
            .filter(|&&(_, i)| crosses_to_the_right(outer_edges[i], corner))
            .count();
        outer_hits % 2 == 1 && !hole_boxes.another_holds(rings, h, corner)
    })
}

/// Whether the ray from `p` to the right crosses edge `e`, its lower end
/// counted and its upper end not. `p` lies on no edge of another ring.
fn crosses_to_the_right(e: Edge, p: PointNm) -> bool {
    if (e.a.y > p.y) == (e.b.y > p.y) {
        return false;
    }
    let upward = e.b.y > e.a.y;
    upward == (orientation(e.a, e.b, p) > 0)
}

/// Each hole's bounds, listed in the grid cells they cover.
struct HoleBoxes<'g> {
    grid: &'g Grid,
    bounds: Vec<RectNm>,
    /// `(cell key, ring)`, sorted.
    entries: Vec<(u64, usize)>,
}

impl<'g> HoleBoxes<'g> {
    /// `None` when listing them would take far more entries than corners.
    fn of(rings: &[&[PointNm]], grid: &'g Grid) -> Option<Self> {
        let bounds: Vec<RectNm> = (rings.iter())
            .map(|ring| RectNm::bounding(ring.iter().copied()))
            .collect::<Option<_>>()?;
        let corners: usize = rings.iter().map(|ring| ring.len()).sum();
        let wanted: u128 = bounds[1..].iter().map(|b| grid.cells_covered(*b)).sum();
        if wanted > entry_budget(corners) {
            return None;
        }
        let mut entries = Vec::with_capacity(usize::try_from(wanted).ok()?);
        for (h, rect) in bounds.iter().enumerate().skip(1) {
            entries.extend(grid.keys_of(*rect).map(|k| (k, h)));
        }
        entries.sort_unstable();
        Some(HoleBoxes {
            grid,
            bounds,
            entries,
        })
    }

    /// Whether a hole other than `own` holds `p`, which lies on no edge of
    /// any other ring.
    fn another_holds(&self, rings: &[&[PointNm]], own: usize, p: PointNm) -> bool {
        let (x, y) = self.grid.cell_of(p);
        let cell = key(x, y);
        let from = self.entries.partition_point(|&(k, _)| k < cell);
        (self.entries[from..].iter())
            .take_while(|&&(k, _)| k == cell)
            .filter(|&&(_, h)| h != own && self.bounds[h].contains_point(p))
            .any(|&(_, h)| point_in_polygon(rings[h], p))
    }
}

#[cfg(test)]
#[path = "simple_region_tests.rs"]
mod tests;
