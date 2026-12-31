//! #4267: a polygon the check passes is one the area step gives back as
//! drawn, so `normalised` gives the same answer with or without the fast
//! path; a polygon it refuses takes the area step.

use signex_types::pcb::Point;
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::{PourCorners, PourFillMode};

use super::*;
use crate::region::{normalised, normalised_by_area};

const MM: i64 = 1_000_000;

fn p(x: i64, y: i64) -> PointNm {
    PointNm::new(x, y)
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<PointNm> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

/// A 10 mm square with the holes `holes`.
fn square_with(holes: Vec<Vec<PointNm>>) -> Polygon {
    Polygon::new(rect(0, 0, 10 * MM, 10 * MM), holes)
}

/// The area step's answer for `polygon` alone.
fn by_area(polygon: &Polygon) -> Vec<Polygon> {
    normalised_by_area(vec![polygon.clone()])
}

/// Asserts the check passes `polygon` and the area step gives it back.
fn assert_simple(polygon: &Polygon) {
    assert!(is_simple_region(polygon), "{polygon:?}");
    assert_eq!(by_area(polygon), vec![polygon.clone()]);
    assert_eq!(normalised(vec![polygon.clone()]), vec![polygon.clone()]);
}

/// Asserts the check refuses `polygon`, so `normalised` is the area step.
fn assert_refused(polygon: &Polygon) {
    assert!(!is_simple_region(polygon), "{polygon:?}");
    assert_eq!(normalised(vec![polygon.clone()]), by_area(polygon));
}

/// A `side` mm square pour holding a grid of 0.25 mm square gaps at a 0.5
/// mm pitch, a border round them: a hatched fill's shape.
fn hatched(side: i64) -> Polygon {
    let (gap, pitch) = (MM / 4, MM / 2);
    let count = (side * MM - gap) / pitch;
    let holes = (0..count)
        .flat_map(|i| (0..count).map(move |j| (i, j)))
        .map(|(i, j)| {
            let (x, y) = (gap + i * pitch, gap + j * pitch);
            // Holes wound clockwise, as the overlay writes them.
            let mut ring = rect(x, y, x + gap, y + gap);
            ring.reverse();
            ring
        })
        .collect();
    Polygon::new(rect(0, 0, side * MM, side * MM), holes)
}

#[test]
fn a_plain_square_passes_and_comes_back_as_drawn() {
    assert_simple(&square_with(Vec::new()));
}

#[test]
fn a_square_with_two_apart_holes_passes() {
    let holes = vec![
        rect(MM, MM, 3 * MM, 3 * MM),
        rect(5 * MM, 5 * MM, 8 * MM, 7 * MM),
    ];
    assert_simple(&square_with(holes));
}

#[test]
fn a_hatched_pour_passes_and_comes_back_as_drawn() {
    let pour = hatched(20);
    assert_eq!(pour.holes.len(), 39 * 39);
    assert_simple(&pour);
}

#[test]
fn a_ring_of_two_corners_is_refused() {
    assert_refused(&Polygon::new(vec![p(0, 0), p(MM, 0)], Vec::new()));
}

#[test]
fn a_corner_on_the_line_through_its_neighbours_is_refused() {
    let outer = vec![p(0, 0), p(5 * MM, 0), p(10 * MM, 0), p(10 * MM, 10 * MM)];
    assert_refused(&Polygon::new(outer, Vec::new()));
}

#[test]
fn a_repeated_corner_is_refused() {
    let outer = vec![p(0, 0), p(10 * MM, 0), p(10 * MM, 0), p(0, 10 * MM)];
    assert_refused(&Polygon::new(outer, Vec::new()));
}

#[test]
fn a_figure_eight_is_refused() {
    let outer = vec![p(0, 0), p(10 * MM, 8 * MM), p(10 * MM, 0), p(0, 4 * MM)];
    assert_refused(&Polygon::new(outer, Vec::new()));
}

/// An outline that comes back to one corner later on touches itself there.
#[test]
fn an_outline_touching_itself_at_a_corner_is_refused() {
    let outer = vec![
        p(0, 0),
        p(4 * MM, 4 * MM),
        p(8 * MM, 0),
        p(8 * MM, 8 * MM),
        p(4 * MM, 4 * MM),
        p(0, 8 * MM),
    ];
    assert_refused(&Polygon::new(outer, Vec::new()));
}

#[test]
fn holes_sharing_an_edge_are_refused() {
    let holes = vec![
        rect(MM, MM, 3 * MM, 3 * MM),
        rect(3 * MM, MM, 5 * MM, 3 * MM),
    ];
    assert_refused(&square_with(holes));
}

#[test]
fn a_hole_corner_on_another_hole_s_edge_is_refused() {
    let triangle = vec![p(3 * MM, 2 * MM), p(5 * MM, MM), p(5 * MM, 3 * MM)];
    assert_refused(&square_with(vec![rect(MM, MM, 3 * MM, 3 * MM), triangle]));
}

#[test]
fn a_hole_touching_the_outer_ring_is_refused() {
    assert_refused(&square_with(vec![rect(0, MM, 2 * MM, 3 * MM)]));
}

#[test]
fn a_hole_crossing_the_outer_ring_is_refused() {
    assert_refused(&square_with(vec![rect(-MM, MM, 2 * MM, 3 * MM)]));
}

#[test]
fn a_hole_outside_the_outer_ring_is_refused() {
    assert_refused(&square_with(vec![rect(12 * MM, MM, 14 * MM, 3 * MM)]));
}

/// The area step absorbs a hole drawn inside another, so the drawn
/// polygon is not its copper.
#[test]
fn a_hole_inside_another_hole_is_refused() {
    let holes = vec![
        rect(MM, MM, 8 * MM, 8 * MM),
        rect(3 * MM, 3 * MM, 5 * MM, 5 * MM),
    ];
    let nested = square_with(holes);
    assert_refused(&nested);
    assert_eq!(
        by_area(&nested)[0].holes.len(),
        1,
        "the inner hole is absorbed"
    );
}

#[test]
fn a_hole_inside_another_hole_inside_a_hatch_is_refused() {
    let mut pour = hatched(5);
    let big = rect(10 * MM, 10 * MM, 14 * MM, 14 * MM);
    pour.outer = rect(0, 0, 15 * MM, 15 * MM);
    pour.holes.push(big);
    pour.holes.push(rect(11 * MM, 11 * MM, 12 * MM, 12 * MM));
    assert_refused(&pour);
}

#[test]
fn holes_sharing_one_corner_are_refused() {
    let holes = vec![
        rect(MM, MM, 3 * MM, 3 * MM),
        rect(3 * MM, 3 * MM, 5 * MM, 5 * MM),
    ];
    assert_refused(&square_with(holes));
}

#[test]
fn a_hole_corner_on_an_outer_corner_is_refused() {
    let triangle = vec![p(0, 0), p(2 * MM, MM), p(MM, 2 * MM)];
    assert_refused(&square_with(vec![triangle]));
}

#[test]
fn a_corner_beyond_the_coordinate_range_is_refused() {
    let far = MAX_ABS_NM + 1;
    let outer = vec![p(0, 0), p(far, 0), p(far, MM), p(0, MM)];
    assert!(!is_simple_region(&Polygon::new(outer, Vec::new())));
}

/// A ring of `n` corners round the origin, every other one at `inner`
/// nm and the rest at `outer` nm: a plain star of `n` long edges.
fn even_star(n: u32, outer: f64, inner: f64) -> Vec<PointNm> {
    (0..n)
        .map(|k| {
            let angle = std::f64::consts::TAU * f64::from(k) / f64::from(n);
            let r = if k % 2 == 0 { outer } else { inner };
            p(
                (r * angle.cos()).round() as i64,
                (r * angle.sin()).round() as i64,
            )
        })
        .collect()
}

/// A plain polygon whose small holes all fall in one grid cell, more edges
/// than [`MAX_EDGES_PER_CELL`]: the check gives up, the area step decides
/// and gives the polygon back as drawn.
#[test]
fn a_cell_holding_too_many_edges_gives_up_to_the_area_step() {
    // 2000 star edges of about 1 mm set the cell; 400 holes of 5 um inside
    // 0.3 mm give 1200 edges, at least 300 in some cell.
    let outer = even_star(2000, 10.0 * MM as f64, 9.0 * MM as f64);
    let holes = (0..400)
        .map(|i| {
            let (x, y) = (MM + (i % 20) * 15_000, MM + (i / 20) * 15_000);
            vec![p(x, y), p(x + 5_000, y), p(x, y + 5_000)]
        })
        .collect();
    let crowded = Polygon::new(outer, holes);
    assert!(!is_simple_region(&crowded));
    assert_eq!(normalised(vec![crowded.clone()]), vec![crowded]);
}

/// A long diagonal edge over a fine grid set by small holes would be
/// listed in a million cells: the check gives up, the area step decides.
#[test]
fn an_edge_over_too_many_cells_gives_up_to_the_area_step() {
    let outer = vec![p(0, 0), p(20 * MM, 0), p(0, 20 * MM)];
    let holes = (0..10)
        .map(|i| {
            let x = MM + i * 50_000;
            rect(x, MM, x + 10_000, MM + 10_000)
        })
        .collect();
    let long = Polygon::new(outer, holes);
    assert!(!is_simple_region(&long));
    assert_eq!(normalised(vec![long.clone()]), vec![long]);
}

/// The pieces the fill gives a hatched pour of `outline` (mm) with 0.25 mm
/// lines and gaps, filled as the fabrication outputs fill it.
fn hatched_fill(outline: &[(f64, f64)], corners: PourCorners) -> Vec<Polygon> {
    let mut pour = crate::tool_fixture::zone(1, 1, POUR_FILL, (0.0, 0.0, 1.0, 1.0));
    pour.outline = (outline.iter()).map(|&(x, y)| Point::new(x, y)).collect();
    pour.fill_mode = PourFillMode::Hatched;
    (pour.hatch_width, pour.hatch_gap) = (0.25, 0.25);
    pour.corners = corners;
    pour.corner_size = 1.0;
    let mut board = crate::tool_fixture::empty_board();
    board.zones = vec![pour];
    let fills = crate::zone_fills_for_output_keeping_edges(&board, &crate::EdgeGaps::none());
    fills.of(0).expect("the pour is filled").pieces.clone()
}

/// Asserts the fill is one piece with many holes and the check passes it,
/// so the Gerber writer takes the fast path on a real hatched fill.
fn assert_fill_passes(pieces: &[Polygon]) {
    let [piece] = pieces else {
        panic!("one piece: {}", pieces.len());
    };
    assert!(piece.holes.len() > 100, "{} gaps", piece.holes.len());
    assert!(is_simple_region(piece), "the check refuses the real fill");
    assert_eq!(by_area(piece), vec![piece.clone()]);
}

#[test]
fn a_real_hatched_fill_of_a_square_pour_passes() {
    let square = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)];
    assert_fill_passes(&hatched_fill(&square, PourCorners::Sharp));
}

/// A slanted edge cuts the gaps along it short, and rounded corners bring
/// arcs into the border: the fill still passes.
#[test]
fn a_real_hatched_fill_with_a_slanted_edge_and_rounded_corners_passes() {
    let outline = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 12.0),
        (12.0, 20.0),
        (0.0, 20.0),
    ];
    assert_fill_passes(&hatched_fill(&outline, PourCorners::Rounded));
}

/// A small seeded generator, so the random test below is the same run to
/// run.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A value in `0..n`.
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// A ring of `n` corners round `centre` at random angles and radii up to
/// `radius`; plain unless rounding lines up three corners or two angles
/// coincide. Every coordinate a multiple of `step`.
fn star_ring(rng: &mut Seeded, centre: PointNm, radius: i64, n: u64, step: i64) -> Vec<PointNm> {
    let mut angles: Vec<u64> = (0..n).map(|_| rng.below(3600)).collect();
    angles.sort_unstable();
    angles.dedup();
    let snap = |v: f64| ((v / step as f64).round() as i64) * step;
    (angles.iter())
        .map(|&tenths| {
            let angle = (tenths as f64 / 10.0).to_radians();
            let r = (radius / 2 + rng.below(radius.unsigned_abs() / 2 + 1) as i64) as f64;
            p(
                centre.x + snap(r * angle.cos()),
                centre.y + snap(r * angle.sin()),
            )
        })
        .collect()
}

/// A ring of `n` corners anywhere in a box of `size`: usually crossing.
fn scrambled_ring(rng: &mut Seeded, size: i64, n: u64, step: i64) -> Vec<PointNm> {
    let cells = (size / step).unsigned_abs();
    (0..n)
        .map(|_| {
            let x = rng.below(cells) as i64 * step;
            let y = rng.below(cells) as i64 * step;
            p(x, y)
        })
        .collect()
}

/// `ring` shrunk by half towards the mean of its corners.
fn shrunk(ring: &[PointNm]) -> Vec<PointNm> {
    let n = i64::try_from(ring.len()).expect("a small ring");
    let cx = ring.iter().map(|q| q.x).sum::<i64>() / n;
    let cy = ring.iter().map(|q| q.y).sum::<i64>() / n;
    ring.iter()
        .map(|q| p(cx + (q.x - cx) / 2, cy + (q.y - cy) / 2))
        .collect()
}

/// One random polygon: a star or scrambled outer ring, then up to four
/// holes (stars near the centre, rectangles anywhere, sometimes one nested
/// in another). A coarse grid makes touching and lined-up corners common,
/// a fine one makes plain polygons common.
fn random_polygon(rng: &mut Seeded) -> Polygon {
    let step = if rng.chance(40) { MM } else { 1_000 };
    let size = 40 * MM;
    let centre = p(size / 2, size / 2);
    let outer = if rng.chance(85) {
        let n = 3 + rng.below(10);
        star_ring(rng, centre, size / 2, n, step)
    } else {
        let n = 3 + rng.below(6);
        scrambled_ring(rng, size, n, step)
    };
    let mut holes = Vec::new();
    for _ in 0..rng.below(5) {
        let hole = if rng.chance(70) {
            let offset = |rng: &mut Seeded| (rng.below(8) as i64 - 4) * MM;
            let (dx, dy) = (offset(rng), offset(rng));
            let at = p(centre.x + dx, centre.y + dy);
            let n = 3 + rng.below(5);
            star_ring(rng, at, 2 * MM, n, step)
        } else {
            let x = (rng.below(40) as i64) * MM;
            let y = (rng.below(40) as i64) * MM;
            let w = (1 + rng.below(6) as i64) * MM;
            rect(x, y, x + w, y + w)
        };
        if rng.chance(10) && hole.len() >= 3 {
            holes.push(shrunk(&hole));
        }
        holes.push(hole);
    }
    Polygon::new(outer, holes)
}

/// About 2000 seeded random polygons: for each one the check passes, the
/// area step gives it back as drawn, so the fast path changes nothing.
/// That half is the evidence; on a refused polygon `normalised` is the area
/// step itself. Both counts are pinned so neither half is empty.
#[test]
fn on_random_polygons_the_fast_path_gives_what_the_area_step_gives() {
    let mut rng = Seeded(0x4267_5eed_cafe_f00d);
    let (mut fast, mut full) = (0, 0);
    for case in 0..2000 {
        let polygon = random_polygon(&mut rng);
        let area = by_area(&polygon);
        if is_simple_region(&polygon) {
            fast += 1;
            assert_eq!(area, vec![polygon.clone()], "case {case}: {polygon:?}");
        } else {
            full += 1;
        }
        assert_eq!(normalised(vec![polygon]), area, "case {case}");
    }
    assert!(fast > 100, "fast path taken {fast} times");
    assert!(full > 100, "area step taken {full} times");
}
