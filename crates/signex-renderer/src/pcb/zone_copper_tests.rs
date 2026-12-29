//! #4339: the canvas fills a solid zone with the copper the design rule
//! check and the Gerber writer read (`pcb_geom::changed_area`): a
//! self-crossing outline as all it encloses, overlapping holes as one, an
//! outline with no area as nothing; the edge line still follows the outline
//! the person drew, and a plain outline is drawn exactly as before. #4343:
//! a rule area is tinted the same way, as picking reads it.

use super::*;
use crate::theme::ResolvedTheme;
use signex_gfx::pipeline::polygon::polygon_fill_triangles;
use signex_gfx::scene::{DirtyFlags, Scene};

fn pt(x: f64, y: f64) -> serde_json::Value {
    serde_json::json!({"x": x, "y": y})
}

/// A board holding one zone on top copper of `fill_type` with `outline`
/// and `holes`.
fn board_with(fill_type: &str, outline: &[(f64, f64)], holes: &[Vec<(f64, f64)>]) -> PcbBoard {
    let ring = |points: &[(f64, f64)]| -> Vec<serde_json::Value> {
        points.iter().map(|&(x, y)| pt(x, y)).collect()
    };
    let holes: Vec<Vec<serde_json::Value>> = holes.iter().map(|hole| ring(hole)).collect();
    serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(1),
        "zones": [{
            "uuid": uuid::Uuid::from_u128(2), "net": 1, "layer": "TopCopper",
            "fill_type": fill_type, "outline": ring(outline), "holes": holes,
        }],
    }))
    .expect("a board")
}

/// A board holding one solid zone on top copper with `outline` and `holes`.
fn board_with_zone(outline: &[(f64, f64)], holes: &[Vec<(f64, f64)>]) -> PcbBoard {
    board_with("solid", outline, holes)
}

/// A board holding one keepout rule area with `outline` and `holes`.
fn board_with_rule_area(outline: &[(f64, f64)], holes: &[Vec<(f64, f64)>]) -> PcbBoard {
    board_with("keepout", outline, holes)
}

/// A five-pointed star of radius 10 about (20, 20), each corner joined to
/// the second one on: its centre is enclosed twice.
fn star() -> Vec<(f64, f64)> {
    let corner = |k: usize| {
        let angle = (90.0 + 144.0 * k as f64).to_radians();
        (20.0 + 10.0 * angle.cos(), 20.0 + 10.0 * angle.sin())
    };
    (0..5).map(corner).collect()
}

/// A small hole in the star's top point.
fn tip_hole() -> Vec<(f64, f64)> {
    vec![(19.5, 26.0), (20.5, 26.0), (20.0, 27.5)]
}

fn xy(ring: &[(f64, f64)]) -> Vec<[f32; 2]> {
    ring.iter().map(|&(x, y)| [x as f32, y as f32]).collect()
}

/// The zone polygons the scene draws for `board`.
fn drawn(board: &PcbBoard) -> Vec<GpuPolygon> {
    let snapshot = PcbSnapshot::from_board(board);
    let theme = ResolvedTheme::builtin_default();
    let mut scene = Scene::default();
    PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::POLYGONS, &mut scene);
    // The board area comes first when the board has an outline; this one
    // has none, so every polygon is the zone's.
    scene.polygons.clone()
}

/// The polygons drawn with an edge line: the zone's outline.
fn stroked(polygons: &[GpuPolygon]) -> Vec<&GpuPolygon> {
    (polygons.iter())
        .filter(|polygon| polygon.stroke_color.is_some())
        .collect()
}

/// Whether any triangle the polygons fill, in a colour that shows, covers
/// `at`.
fn filled(polygons: &[GpuPolygon], at: [f32; 2]) -> bool {
    let inside = |t: &[[f32; 2]; 3]| {
        let side = |a: [f32; 2], b: [f32; 2]| {
            (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])
        };
        let (d0, d1, d2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
        (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
    };
    (polygons.iter())
        .filter(|polygon| polygon.fill_color[3] > 0.0)
        .any(|polygon| polygon_fill_triangles(polygon).iter().any(inside))
}

/// The star's centre, enclosed by both its lobes, is copper to the check.
/// The snapshot keeps the drawn five corners and holds one piece of copper:
/// the star's outline, ten corners, with the hole. The canvas fills the
/// centre and the point above the hole, leaves the hole empty, and strokes
/// the five drawn corners.
#[test]
fn a_self_crossing_outline_with_a_hole_draws_its_overlap_filled() {
    let board = board_with_zone(&star(), &[tip_hole()]);
    let snapshot = PcbSnapshot::from_board(&board);
    assert_eq!(snapshot.zones.len(), 1);
    let zone = &snapshot.zones[0];
    assert_eq!(zone.vertices, xy(&star()), "the drawn outline is kept");
    let solid = zone.pieces.as_ref().expect("copper other than drawn");
    assert_eq!(solid.len(), 1, "one piece: {solid:?}");
    assert_eq!(solid[0].vertices.len(), 10, "the star's outline");
    assert_eq!(solid[0].holes.len(), 1, "the hole");

    let polygons = drawn(&board);
    assert!(filled(&polygons, [20.0, 20.0]), "the centre is copper");
    assert!(
        filled(&polygons, [20.0, 28.5]),
        "the point above the hole is copper"
    );
    assert!(!filled(&polygons, [20.0, 26.5]), "the hole stays empty");
    let edges = stroked(&polygons);
    assert_eq!(edges.len(), 1);
    assert_eq!(
        edges[0].vertices,
        xy(&star()),
        "the edge follows the drawing"
    );
    assert_eq!(edges[0].fill_color[3], 0.0, "the drawn edge fills nothing");
}

/// An outline whose corners all lie on one line holds no copper: nothing is
/// filled, and its outline is still stroked, so it stays visible.
#[test]
fn an_outline_with_no_area_fills_nothing_and_keeps_its_edge() {
    let line = [(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)];
    let board = board_with_zone(&line, &[]);
    let snapshot = PcbSnapshot::from_board(&board);
    assert_eq!(snapshot.zones.len(), 1);
    assert_eq!(snapshot.zones[0].pieces, Some(Vec::new()), "no copper");

    let polygons = drawn(&board);
    assert!(polygons.iter().all(|polygon| polygon.fill_color[3] == 0.0));
    let edges = stroked(&polygons);
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].vertices, xy(&line));
}

/// Two holes that overlap: the overlap draws empty, never filled again by
/// even-odd. The later hole breaks the holes' rule and is no cut-out
/// (`Zone::usable_holes`, #897, said when the board opens), as the check
/// and the Gerber writer read it too, so the zone is drawn as before.
#[test]
fn two_overlapping_holes_draw_the_overlap_empty() {
    let outline = [(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)];
    let a = vec![(2.0, 2.0), (5.0, 2.0), (5.0, 4.0), (2.0, 4.0)];
    let b = vec![(4.0, 2.0), (7.0, 2.0), (7.0, 4.0), (4.0, 4.0)];
    let board = board_with_zone(&outline, &[a.clone(), b]);
    let snapshot = PcbSnapshot::from_board(&board);
    assert_eq!(
        snapshot.zones[0].holes,
        vec![xy(&a)],
        "the later is dropped"
    );
    assert_eq!(snapshot.zones[0].pieces, None);

    let polygons = drawn(&board);
    assert!(!filled(&polygons, [4.5, 3.0]), "the overlap is empty");
    assert!(!filled(&polygons, [3.0, 3.0]), "the first hole is empty");
    assert!(filled(&polygons, [8.5, 3.0]), "beside the holes is copper");
}

/// A plain rectangle with a hole is drawn exactly as it was: its outline
/// and its hole, as the board holds them, and no other copper.
#[test]
fn a_plain_rectangle_with_a_hole_draws_as_before() {
    let outline = [(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)];
    let hole = vec![(3.0, 2.0), (5.0, 2.0), (5.0, 4.0), (3.0, 4.0)];
    let board = board_with_zone(&outline, std::slice::from_ref(&hole));
    let snapshot = PcbSnapshot::from_board(&board);

    assert_eq!(snapshot.zones.len(), 1);
    assert_eq!(snapshot.zones[0].vertices, xy(&outline));
    assert_eq!(snapshot.zones[0].holes, vec![xy(&hole)]);
    assert_eq!(snapshot.zones[0].pieces, None);
}

/// #4343: a self-crossing rule area with a hole is tinted where picking
/// reads it: the lobes' overlap is tinted, the hole is not, and the edge
/// follows the five drawn corners with no fill of its own. Before, the
/// canvas tinted it by even-odd and left the overlap bare.
#[test]
fn a_self_crossing_rule_area_with_a_hole_tints_its_overlap() {
    let board = board_with_rule_area(&star(), &[tip_hole()]);
    let snapshot = PcbSnapshot::from_board(&board);
    assert!(snapshot.zones.is_empty());
    assert_eq!(snapshot.rule_areas.len(), 1);
    let area = &snapshot.rule_areas[0];
    assert_eq!(area.vertices, xy(&star()), "the drawn outline is kept");
    let pieces = area.pieces.as_ref().expect("an area other than drawn");
    assert_eq!(pieces.len(), 1, "one piece: {pieces:?}");
    assert_eq!(pieces[0].vertices.len(), 10, "the star's outline");
    assert_eq!(pieces[0].holes.len(), 1, "the hole");

    let polygons = drawn(&board);
    assert!(filled(&polygons, [20.0, 20.0]), "the overlap is tinted");
    assert!(filled(&polygons, [20.0, 28.5]), "above the hole is tinted");
    assert!(!filled(&polygons, [20.0, 26.5]), "the hole is not");
    let edges = stroked(&polygons);
    assert_eq!(edges.len(), 1);
    assert_eq!(
        edges[0].vertices,
        xy(&star()),
        "the edge follows the drawing"
    );
    assert_eq!(edges[0].fill_color[3], 0.0, "the drawn edge fills nothing");
}

/// A plain rule area is drawn as before: one polygon, its outline and hole
/// as the board holds them, tinted and stroked, and no pieces.
#[test]
fn a_plain_rule_area_draws_as_before() {
    let outline = [(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)];
    let hole = vec![(3.0, 2.0), (5.0, 2.0), (5.0, 4.0), (3.0, 4.0)];
    let board = board_with_rule_area(&outline, std::slice::from_ref(&hole));
    let snapshot = PcbSnapshot::from_board(&board);
    assert_eq!(snapshot.rule_areas.len(), 1);
    assert_eq!(snapshot.rule_areas[0].pieces, None);

    let polygons = drawn(&board);
    assert_eq!(polygons.len(), 1);
    assert_eq!(polygons[0].vertices, xy(&outline));
    assert_eq!(polygons[0].holes, vec![xy(&hole)]);
    assert!(polygons[0].fill_color[3] > 0.0, "tinted");
    assert!(polygons[0].stroke_color.is_some(), "stroked");
}
