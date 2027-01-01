//! Which of a zone's holes can be drawn as cut-outs (#897).
//!
//! `Zone.holes` documents its invariant: each hole is a simple ring of at
//! least 3 vertices, lies strictly inside the outline, and is disjoint from
//! every other hole. The parser does not enforce it. The GPU fill and the CPU
//! even-odd fill only agree on holes that keep it, so both render paths draw
//! only [`Zone::usable_holes`], and the app reports [`Zone::hole_problems`]
//! when a board is opened or reloaded.
//!
//! Each ring's bounding box is computed once and checked before any edge
//! test, so holes far apart (the common case: a grid of via clearances) cost
//! a box comparison, not an edge-by-edge scan. The kept holes are binned in
//! a uniform grid over the holes' boxes, so a hole is usually compared only
//! with the kept holes whose boxes share a cell with its own (#4506). A hole
//! whose box covers many cells, or whose cells hold every kept hole, is
//! compared with all of them, so no hole is compared with more kept holes
//! than before; the result is the same as comparing it with all of them.

use crate::pcb::{Point, Zone};

/// Why a hole is not drawn as a cut-out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoleProblem {
    /// Fewer than 3 vertices.
    Malformed,
    /// A coordinate is NaN or infinite.
    NotFinite,
    /// Two of its own edges cross or touch.
    SelfIntersecting,
    /// Some part lies on or outside the zone outline.
    NotInsideOutline,
    /// It touches, crosses or nests with the hole at this index, which
    /// comes earlier in `holes` and was kept.
    OverlapsHole(usize),
}

impl HoleProblem {
    pub fn describe(self) -> String {
        match self {
            Self::Malformed => "has fewer than 3 vertices".into(),
            Self::NotFinite => "has a non-finite coordinate".into(),
            Self::SelfIntersecting => "crosses itself".into(),
            Self::NotInsideOutline => "is not strictly inside the outline".into(),
            Self::OverlapsHole(other) => format!("touches or overlaps hole {other}"),
        }
    }
}

impl Zone {
    /// Indices into [`Zone::holes`] of the holes that keep the invariant,
    /// in order. Holes are checked in file order and an overlap drops the
    /// later one, so one large bad hole listed first suppresses every valid
    /// hole it overlaps.
    pub fn usable_holes(&self) -> Vec<usize> {
        self.classify_holes().0
    }

    /// Every hole that is not drawn as a cut-out, with the reason.
    pub fn hole_problems(&self) -> Vec<(usize, HoleProblem)> {
        self.classify_holes().1
    }

    fn classify_holes(&self) -> (Vec<usize>, Vec<(usize, HoleProblem)>) {
        if self.outline.len() < 3 || !ring_is_finite(&self.outline) {
            let all = (0..self.holes.len())
                .map(|i| (i, HoleProblem::NotInsideOutline))
                .collect();
            return (Vec::new(), all);
        }
        let outline = Ring::new(&self.outline);
        let alone: Vec<_> = (self.holes.iter())
            .map(|hole| check_alone(hole, &outline))
            .collect();
        let mut kept = KeptHoles::new(Grid::over(alone.iter().filter_map(|r| r.as_ref().ok())));
        let mut usable = Vec::new();
        let mut problems = Vec::new();
        for (index, checked) in alone.iter().enumerate() {
            match checked {
                Err(problem) => problems.push((index, *problem)),
                Ok(ring) => match kept.first_met_by(ring) {
                    Some(other) => problems.push((index, HoleProblem::OverlapsHole(other))),
                    None => {
                        kept.insert(index, ring);
                        usable.push(index);
                    }
                },
            }
        }
        (usable, problems)
    }
}

/// The checks of one hole on its own: every one but the overlap with the
/// other holes, in the order their problems take precedence.
fn check_alone<'a>(hole: &'a [Point], outline: &Ring<'_>) -> Result<Ring<'a>, HoleProblem> {
    if hole.len() < 3 {
        return Err(HoleProblem::Malformed);
    }
    if !ring_is_finite(hole) {
        return Err(HoleProblem::NotFinite);
    }
    let ring = Ring::new(hole);
    if ring.self_intersects() {
        return Err(HoleProblem::SelfIntersecting);
    }
    if !ring.strictly_inside(outline) {
        return Err(HoleProblem::NotInsideOutline);
    }
    Ok(ring)
}

/// Cells per side of the grid at most, so its memory stays bounded.
const MAX_GRID_SIDE: usize = 512;

/// A ring whose box covers more cells than this is not binned: kept, it is
/// listed apart and compared with every later hole; checked, it is
/// compared with every kept hole.
const MAX_BINNED_CELLS: usize = 64;

/// The holes kept so far, binned by their bounding boxes. The cells hold
/// positions in `kept`, which is in file order.
struct KeptHoles<'r, 'a> {
    grid: Grid,
    cells: Vec<Vec<usize>>,
    /// Kept holes too wide to bin.
    wide: Vec<usize>,
    /// Every kept hole: its index in `Zone::holes` and its ring.
    kept: Vec<(usize, &'r Ring<'a>)>,
    /// Per kept hole, the last lookup that collected it, so a lookup takes
    /// each one once however many cells they share.
    seen: Vec<usize>,
    lookup: usize,
    /// The kept holes the current lookup collected.
    near: Vec<usize>,
}

impl<'r, 'a> KeptHoles<'r, 'a> {
    fn new(grid: Grid) -> Self {
        Self {
            cells: vec![Vec::new(); grid.side * grid.side],
            grid,
            wide: Vec::new(),
            kept: Vec::new(),
            seen: Vec::new(),
            lookup: 0,
            near: Vec::new(),
        }
    }

    fn insert(&mut self, index: usize, ring: &'r Ring<'a>) {
        let position = self.kept.len();
        self.kept.push((index, ring));
        self.seen.push(0);
        let span = self.grid.span(ring);
        if span.cells() > MAX_BINNED_CELLS {
            self.wide.push(position);
            return;
        }
        for cell in span.indices(self.grid.side) {
            self.cells[cell].push(position);
        }
    }

    /// The first kept hole, in file order, that `ring` is not disjoint
    /// from. A kept hole whose box does not meet `ring`'s is disjoint from
    /// it, and two boxes that meet share a point, so a cell: comparing only
    /// the kept holes in `ring`'s cells, in file order, finds the same one.
    /// A wide `ring`, or one whose cells hold every kept hole, is compared
    /// with all of them, so no lookup compares more holes than that.
    fn first_met_by(&mut self, ring: &Ring<'_>) -> Option<usize> {
        let span = self.grid.span(ring);
        let binned = span.cells() <= MAX_BINNED_CELLS && self.collect_near(&span);
        let kept = &self.kept;
        let meets = |&position: &usize| !ring.disjoint_from(kept[position].1);
        let first = if binned {
            self.near.sort_unstable();
            self.near.iter().copied().find(meets)
        } else {
            (0..kept.len()).find(meets)
        };
        first.map(|position| kept[position].0)
    }

    /// Collect into `near`, each once, the kept holes in `span`'s cells and
    /// the wide ones; false, and stopped, once they are every kept hole.
    fn collect_near(&mut self, span: &Span) -> bool {
        self.lookup += 1;
        self.near.clear();
        let binned = span.indices(self.grid.side).flat_map(|c| &self.cells[c]);
        for &position in binned.chain(&self.wide) {
            if self.seen[position] == self.lookup {
                continue;
            }
            self.seen[position] = self.lookup;
            self.near.push(position);
            if self.near.len() >= self.kept.len() {
                return false;
            }
        }
        true
    }
}

/// A square grid of `side` by `side` cells over a box.
struct Grid {
    min: Point,
    size: Point,
    side: usize,
}

impl Grid {
    /// About one cell per ring, over the rings' boxes.
    fn over<'b, 'c: 'b>(rings: impl Iterator<Item = &'b Ring<'c>>) -> Self {
        let mut min = Point {
            x: f64::INFINITY,
            y: f64::INFINITY,
        };
        let mut max = Point {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        };
        let mut count = 0usize;
        for ring in rings {
            min = Point {
                x: min.x.min(ring.min.x),
                y: min.y.min(ring.min.y),
            };
            max = Point {
                x: max.x.max(ring.max.x),
                y: max.y.max(ring.max.y),
            };
            count += 1;
        }
        let side = (count as f64).sqrt().ceil() as usize;
        let side = side.clamp(1, MAX_GRID_SIDE);
        let cells = side as f64;
        let size = Point {
            x: (max.x - min.x) / cells,
            y: (max.y - min.y) / cells,
        };
        Self { min, size, side }
    }

    /// The cells `ring`'s box covers.
    fn span(&self, ring: &Ring<'_>) -> Span {
        let column = |x| cell_of(x, self.min.x, self.size.x, self.side);
        let row = |y| cell_of(y, self.min.y, self.size.y, self.side);
        Span {
            columns: (column(ring.min.x), column(ring.max.x)),
            rows: (row(ring.min.y), row(ring.max.y)),
        }
    }
}

/// The cell along one axis that `v` falls in, the edge cells taking what is
/// past them. It never decreases as `v` grows, which is what makes two
/// meeting boxes share a cell. A cell size of zero, or one past the range
/// of `f64`, puts everything in the first cell.
fn cell_of(v: f64, origin: f64, size: f64, side: usize) -> usize {
    if !(size.is_finite() && size > 0.0) {
        return 0;
    }
    ((v - origin) / size).floor().clamp(0.0, (side - 1) as f64) as usize
}

/// The cells a box covers: first and last column, first and last row.
struct Span {
    columns: (usize, usize),
    rows: (usize, usize),
}

impl Span {
    fn cells(&self) -> usize {
        (self.columns.1 - self.columns.0 + 1) * (self.rows.1 - self.rows.0 + 1)
    }

    fn indices(&self, side: usize) -> impl Iterator<Item = usize> + use<> {
        let (columns, rows) = (self.columns, self.rows);
        (rows.0..=rows.1).flat_map(move |row| (columns.0..=columns.1).map(move |c| row * side + c))
    }
}

fn ring_is_finite(ring: &[Point]) -> bool {
    ring.iter().all(|p| p.x.is_finite() && p.y.is_finite())
}

/// A ring with its bounding box.
struct Ring<'a> {
    points: &'a [Point],
    min: Point,
    max: Point,
}

impl<'a> Ring<'a> {
    fn new(points: &'a [Point]) -> Self {
        let mut min = points[0];
        let mut max = points[0];
        for p in points {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        Self { points, min, max }
    }

    /// Bounding boxes overlap or touch.
    fn boxes_meet(&self, other: &Ring<'_>) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
    }

    fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let n = self.points.len();
        (0..n).map(move |i| (self.points[i], self.points[(i + 1) % n]))
    }

    /// Two edges that are not neighbours in the ring share a point.
    fn self_intersects(&self) -> bool {
        let n = self.points.len();
        let edge = |i: usize| (self.points[i], self.points[(i + 1) % n]);
        (0..n).any(|i| {
            ((i + 2)..n).filter(|&j| !(i == 0 && j == n - 1)).any(|j| {
                let ((p, q), (r, s)) = (edge(i), edge(j));
                segments_meet(p, q, r, s)
            })
        })
    }

    fn touches(&self, other: &Ring<'_>) -> bool {
        self.boxes_meet(other)
            && self
                .edges()
                .any(|(p, q)| other.edges().any(|(r, s)| segments_meet(p, q, r, s)))
    }

    /// Every vertex strictly inside `outer`, and no edge meets one of its.
    fn strictly_inside(&self, outer: &Ring<'_>) -> bool {
        let box_inside = self.min.x > outer.min.x
            && self.max.x < outer.max.x
            && self.min.y > outer.min.y
            && self.max.y < outer.max.y;
        box_inside && point_in_ring(self.points[0], outer.points) && !self.touches(outer)
    }

    /// Neither ring touches, crosses or contains the other.
    fn disjoint_from(&self, other: &Ring<'_>) -> bool {
        if !self.boxes_meet(other) {
            return true;
        }
        !self.touches(other)
            && !point_in_ring(self.points[0], other.points)
            && !point_in_ring(other.points[0], self.points)
    }
}

/// Even-odd ray cast. Used only once edge contact has been ruled out, so a
/// point on an edge never reaches it.
fn point_in_ring(p: Point, ring: &[Point]) -> bool {
    let n = ring.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn orient(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn within_box(a: Point, b: Point, p: Point) -> bool {
    p.x >= a.x.min(b.x) && p.x <= a.x.max(b.x) && p.y >= a.y.min(b.y) && p.y <= a.y.max(b.y)
}

/// Segments `pq` and `rs` share at least one point (crossing or touching).
fn segments_meet(p: Point, q: Point, r: Point, s: Point) -> bool {
    let (d1, d2) = (orient(r, s, p), orient(r, s, q));
    let (d3, d4) = (orient(p, q, r), orient(p, q, s));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    (d1 == 0.0 && within_box(r, s, p))
        || (d2 == 0.0 && within_box(r, s, q))
        || (d3 == 0.0 && within_box(p, q, r))
        || (d4 == 0.0 && within_box(p, q, s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![
            Point { x: x0, y: y0 },
            Point { x: x1, y: y0 },
            Point { x: x1, y: y1 },
            Point { x: x0, y: y1 },
        ]
    }

    fn zone(holes: Vec<Vec<Point>>) -> Zone {
        Zone {
            uuid: Uuid::nil(),
            net: 0,
            net_name: String::new(),
            layer: "TopCopper".into(),
            outline: rect(0.0, 0.0, 10.0, 10.0),
            holes,
            priority: 0,
            fill_type: String::new(),
            thermal_relief: false,
            thermal_gap: 0.0,
            thermal_width: 0.0,
            clearance: 0.0,
            min_thickness: 0.0,
            min_island_area: 0.0,
            neck_width: 0.0,
            remove_dead_islands: false,
            edge_clearance: None,
            shelved: false,
            unfilled: false,
            corners: Default::default(),
            corner_size: 0.0,
            fill_mode: Default::default(),
            hatch_width: 0.0,
            hatch_gap: 0.0,
            blanket: None,
            keepout_forbids: None,
            source_fill: None,
            unknown: Default::default(),
            locked: false,
        }
    }

    #[test]
    fn disjoint_holes_strictly_inside_are_kept() {
        let z = zone(vec![rect(1.0, 1.0, 3.0, 3.0), rect(5.0, 5.0, 7.0, 7.0)]);
        assert_eq!(z.usable_holes(), [0, 1]);
        assert!(z.hole_problems().is_empty());
    }

    #[test]
    fn a_hole_outside_or_touching_the_outline_is_dropped() {
        let z = zone(vec![
            rect(20.0, 20.0, 22.0, 22.0),
            rect(6.0, 4.0, 10.0, 6.0),
            rect(8.0, 8.0, 12.0, 12.0),
            rect(1.0, 1.0, 2.0, 2.0),
        ]);
        assert_eq!(z.usable_holes(), [3]);
        assert!(
            z.hole_problems()
                .iter()
                .all(|(_, p)| *p == HoleProblem::NotInsideOutline)
        );
    }

    #[test]
    fn overlapping_nested_or_touching_holes_keep_only_the_first() {
        let z = zone(vec![
            rect(2.0, 2.0, 6.0, 6.0),
            rect(4.0, 4.0, 8.0, 8.0),
            rect(3.0, 3.0, 4.0, 4.0),
            rect(6.0, 2.0, 7.0, 3.0),
        ]);
        assert_eq!(z.usable_holes(), [0]);
        assert_eq!(
            z.hole_problems(),
            [
                (1, HoleProblem::OverlapsHole(0)),
                (2, HoleProblem::OverlapsHole(0)),
                (3, HoleProblem::OverlapsHole(0))
            ]
        );
    }

    #[test]
    fn malformed_and_non_finite_holes_are_dropped() {
        let mut nan = rect(1.0, 1.0, 2.0, 2.0);
        nan[1].x = f64::NAN;
        let z = zone(vec![rect(1.0, 1.0, 2.0, 2.0)[..2].to_vec(), nan]);
        assert_eq!(
            z.hole_problems(),
            [(0, HoleProblem::Malformed), (1, HoleProblem::NotFinite)]
        );
    }

    /// #901 review: a bow-tie hole has zero signed area; the GPU drew it
    /// solid while the CPU even-odd fill cut two triangles.
    #[test]
    fn a_self_intersecting_hole_is_dropped() {
        let p = |x, y| Point { x, y };
        let z = zone(vec![vec![
            p(2.0, 2.0),
            p(6.0, 6.0),
            p(6.0, 2.0),
            p(2.0, 6.0),
        ]]);
        assert_eq!(z.hole_problems(), [(0, HoleProblem::SelfIntersecting)]);
    }

    /// A grid of valid holes, the via-clearance case the bounding boxes keep
    /// cheap (#901 review), is kept whole.
    #[test]
    fn a_large_grid_of_holes_is_kept_whole() {
        let mut holes = Vec::new();
        for i in 0..32 {
            for j in 0..32 {
                let (x, y) = (1.0 + 3.0 * f64::from(i), 1.0 + 3.0 * f64::from(j));
                holes.push(rect(x, y, x + 1.0, y + 1.0));
            }
        }
        let mut z = zone(holes);
        z.outline = rect(0.0, 0.0, 100.0, 100.0);
        assert_eq!(z.usable_holes().len(), 1024);
    }

    /// Of 65,535 small holes, all are kept but the last, a copy of the first
    /// (#4506). Comparing every hole with every kept one would take about two
    /// billion box tests here; the grid takes a few per hole.
    #[test]
    fn sixty_five_thousand_holes_keep_all_but_the_copy_of_the_first() {
        let mut holes = Vec::new();
        for i in 0..256 {
            for j in 0..256 {
                let (x, y) = (1.0 + 3.0 * f64::from(i), 1.0 + 3.0 * f64::from(j));
                holes.push(rect(x, y, x + 1.0, y + 1.0));
            }
        }
        holes.truncate(65_534);
        holes.push(holes[0].clone());
        let mut z = zone(holes);
        z.outline = rect(0.0, 0.0, 800.0, 800.0);
        let (usable, problems) = z.classify_holes();
        assert_eq!(usable.len(), 65_534);
        assert_eq!(problems, [(65_534, HoleProblem::OverlapsHole(0))]);
    }

    /// The rule the grid stands in for: every hole that passes on its own
    /// compared with every kept hole, in file order.
    fn classify_by_scan(z: &Zone) -> (Vec<usize>, Vec<(usize, HoleProblem)>) {
        let outline = Ring::new(&z.outline);
        let mut kept: Vec<(usize, Ring<'_>)> = Vec::new();
        let mut problems = Vec::new();
        for (index, hole) in z.holes.iter().enumerate() {
            let checked = check_alone(hole, &outline).and_then(|ring| {
                match kept.iter().find(|(_, k)| !ring.disjoint_from(k)) {
                    Some((other, _)) => Err(HoleProblem::OverlapsHole(*other)),
                    None => Ok(ring),
                }
            });
            match checked {
                Ok(ring) => kept.push((index, ring)),
                Err(problem) => problems.push((index, problem)),
            }
        }
        (kept.into_iter().map(|(i, _)| i).collect(), problems)
    }

    /// A seeded linear congruential generator: the same sets on every run.
    struct Lcg(u64);

    impl Lcg {
        fn below(&mut self, n: u64) -> u64 {
            self.0 = (self.0)
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % n
        }

        /// A lattice coordinate, so that edges meet and boxes tie exactly.
        fn at(&mut self, n: u64) -> f64 {
            self.below(n) as f64
        }
    }

    /// A hole of a random shape and size, past the outline at times: small
    /// rectangles and triangles mostly, a large one now and then (wider than
    /// the grid bins), a copy of an earlier hole, a bow-tie, a malformed or
    /// a non-finite ring.
    fn random_hole(rng: &mut Lcg, earlier: &[Vec<Point>]) -> Vec<Point> {
        let p = |x, y| Point { x, y };
        let (x, y) = (rng.at(44), rng.at(44));
        let (w, h) = match rng.below(10) {
            0 => (1.0 + rng.at(40), 1.0 + rng.at(40)),
            _ => (1.0 + rng.at(4), 1.0 + rng.at(4)),
        };
        match rng.below(20) {
            0 if !earlier.is_empty() => earlier[rng.below(earlier.len() as u64) as usize].clone(),
            1 => vec![p(x, y), p(x + w, y + h), p(x + w, y), p(x, y + h)],
            2 => vec![p(x, y), p(x + w, y)],
            3 => vec![p(x, y), p(f64::NAN, y), p(x, y + h)],
            4..=9 => vec![p(x, y), p(x + w, y), p(x + w / 2.0, y + h)],
            _ => rect(x, y, x + w, y + h),
        }
    }

    /// How often each way of looking up the kept holes ran.
    #[derive(Debug, Default)]
    struct Branches {
        /// A wide hole was kept.
        wide_kept: usize,
        /// A binned hole met a kept one that only the wide list held.
        via_wide: usize,
        /// A wide hole was compared with every kept hole.
        wide_scan: usize,
        /// A binned hole's cells held every kept hole.
        every_kept_near: usize,
        /// The grid had a cell size of zero along an axis.
        zero_cell: usize,
    }

    /// `classify_holes`, counting which branch each lookup takes. The
    /// counting mirrors the branch decisions; the lookups are the real ones.
    fn classify_counting(z: &Zone, branches: &mut Branches) -> Vec<usize> {
        let outline = Ring::new(&z.outline);
        let alone: Vec<_> = (z.holes.iter())
            .map(|hole| check_alone(hole, &outline))
            .collect();
        let grid = Grid::over(alone.iter().filter_map(|r| r.as_ref().ok()));
        let passing = alone.iter().filter(|r| r.is_ok()).count();
        if passing > 1 && !(grid.size.x > 0.0 && grid.size.y > 0.0) {
            branches.zero_cell += 1;
        }
        let mut kept = KeptHoles::new(grid);
        let mut usable = Vec::new();
        for (index, ring) in alone.iter().enumerate() {
            let Ok(ring) = ring else { continue };
            let span = kept.grid.span(ring);
            let wide = span.cells() > MAX_BINNED_CELLS;
            if wide {
                branches.wide_scan += 1;
            } else if !kept.collect_near(&span) {
                branches.every_kept_near += 1;
            }
            match kept.first_met_by(ring) {
                Some(other) => {
                    let position = kept.kept.iter().position(|(i, _)| *i == other);
                    if !wide && kept.wide.contains(&position.expect("a kept hole")) {
                        branches.via_wide += 1;
                    }
                }
                None => {
                    branches.wide_kept += usize::from(wide);
                    kept.insert(index, ring);
                    usable.push(index);
                }
            }
        }
        usable
    }

    /// The grid gives what comparing with every kept hole gives, over
    /// seeded random sets of touching, crossing, nested, equal-boxed and
    /// duplicate holes, in a square and in a concave outline, and over holes
    /// of zero width in one column; every branch of the lookup runs.
    #[test]
    fn the_grid_keeps_the_same_holes_as_a_full_scan() {
        let p = |x, y| Point { x, y };
        let concave = vec![
            p(0.0, 0.0),
            p(40.0, 0.0),
            p(40.0, 20.0),
            p(20.0, 20.0),
            p(20.0, 40.0),
            p(0.0, 40.0),
        ];
        let mut zones = Vec::new();
        for seed in 0..300u64 {
            let mut rng = Lcg(seed);
            let count = 1 + rng.below(400) as usize;
            let mut holes = Vec::with_capacity(count);
            for _ in 0..count {
                let hole = random_hole(&mut rng, &holes);
                holes.push(hole);
            }
            let mut z = zone(holes);
            z.outline = match seed % 2 {
                0 => rect(0.0, 0.0, 40.0, 40.0),
                _ => concave.clone(),
            };
            zones.push(z);
        }
        // No seed gives a grid of zero cell size: holes of zero width (three
        // points on a line pass the checks), all in one column.
        let column = |y: f64| vec![p(5.0, y), p(5.0, y + 1.0), p(5.0, y + 2.0)];
        zones.push(zone(vec![column(1.0), column(4.0), column(1.0)]));
        let (mut usable, mut overlaps) = (0, 0);
        let mut branches = Branches::default();
        for (case, z) in zones.iter().enumerate() {
            let got = z.classify_holes();
            assert_eq!(got, classify_by_scan(z), "case {case}");
            assert_eq!(classify_counting(z, &mut branches), got.0, "case {case}");
            usable += got.0.len();
            overlaps += (got.1.iter())
                .filter(|(_, problem)| matches!(problem, HoleProblem::OverlapsHole(_)))
                .count();
        }
        // Not vacuous: holes are kept and holes are dropped for overlaps,
        // and every branch ran.
        assert!(usable > 1000 && overlaps > 1000, "{usable} {overlaps}");
        let b = &branches;
        let counts = [
            b.wide_kept,
            b.via_wide,
            b.wide_scan,
            b.every_kept_near,
            b.zero_cell,
        ];
        assert!(counts.iter().all(|&n| n > 0), "{branches:?}");
    }
}
