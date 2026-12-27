//! #4339: the canvas draws a solid zone as the copper the design rule check
//! and the Gerber writer read (`pcb_geom::drawn_or_normalised`): a
//! self-crossing outline as all it encloses, an outline with no area as
//! nothing, and a plain outline exactly as before.

use super::*;
use crate::theme::ResolvedTheme;
use signex_gfx::pipeline::polygon::polygon_fill_triangles;
use signex_gfx::scene::{DirtyFlags, Scene};

fn pt(x: f64, y: f64) -> serde_json::Value {
    serde_json::json!({"x": x, "y": y})
}

/// A board holding one solid zone on top copper with `outline` and `holes`.
fn board_with_zone(outline: &[(f64, f64)], holes: &[Vec<(f64, f64)>]) -> PcbBoard {
    let ring = |points: &[(f64, f64)]| -> Vec<serde_json::Value> {
        points.iter().map(|&(x, y)| pt(x, y)).collect()
    };
    let holes: Vec<Vec<serde_json::Value>> = holes.iter().map(|hole| ring(hole)).collect();
    serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(1),
        "zones": [{
            "uuid": uuid::Uuid::from_u128(2), "net": 1, "layer": "TopCopper",
            "fill_type": "solid", "outline": ring(outline), "holes": holes,
        }],
    }))
    .expect("a board")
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

/// Whether any triangle the polygons fill covers `at`.
fn filled(polygons: &[GpuPolygon], at: [f32; 2]) -> bool {
    let inside = |t: &[[f32; 2]; 3]| {
        let side = |a: [f32; 2], b: [f32; 2]| {
            (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0])
        };
        let (d0, d1, d2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
        (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
    };
    (polygons.iter()).any(|polygon| polygon_fill_triangles(polygon).iter().any(inside))
}

/// The star's centre, enclosed by both its lobes, is copper to the check:
/// with a hole in a point the canvas filled it by even-odd and left it
/// empty; now it is filled, and the hole stays empty.
#[test]
fn a_self_crossing_outline_with_a_hole_draws_its_overlap_filled() {
    let polygons = drawn(&board_with_zone(&star(), &[tip_hole()]));

    assert!(filled(&polygons, [20.0, 20.0]), "the centre is copper");
    assert!(
        filled(&polygons, [20.0, 28.5]),
        "the point above the hole is copper"
    );
    assert!(!filled(&polygons, [20.0, 26.5]), "the hole stays empty");
}

/// An outline whose corners all lie on one line holds no copper: nothing is
/// drawn for it.
#[test]
fn an_outline_with_no_area_draws_nothing() {
    let board = board_with_zone(&[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)], &[]);
    let snapshot = PcbSnapshot::from_board(&board);
    assert!(snapshot.zones.is_empty(), "{:?}", snapshot.zones);
    assert!(drawn(&board).is_empty());
}

/// A plain rectangle with a hole is drawn exactly as it was: its outline
/// and its hole, as the board holds them.
#[test]
fn a_plain_rectangle_with_a_hole_draws_as_before() {
    let outline = [(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)];
    let hole = vec![(3.0, 2.0), (5.0, 2.0), (5.0, 4.0), (3.0, 4.0)];
    let board = board_with_zone(&outline, std::slice::from_ref(&hole));
    let snapshot = PcbSnapshot::from_board(&board);

    assert_eq!(snapshot.zones.len(), 1);
    let xy = |ring: &[(f64, f64)]| -> Vec<[f32; 2]> {
        ring.iter().map(|&(x, y)| [x as f32, y as f32]).collect()
    };
    assert_eq!(snapshot.zones[0].vertices, xy(&outline));
    assert_eq!(snapshot.zones[0].holes, vec![xy(&hole)]);
}
