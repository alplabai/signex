//! #4416: the fabrication fill of a pour keeps its clearance from an
//! unplated hole that lists no copper layer, on the top and the bottom
//! copper alike, so the drill never cuts through poured copper.

use signex_types::pcb::{NetDef, PadShape, PadType, PcbBoard, Point, Zone};
use signex_types::zone_pour::POUR_FILL;
use uuid::Uuid;

use super::fixture::{drilled, empty_board, footprint, p, pad};
use super::zone;
use crate::fab::FabExtras;

/// The hole's centre, its drill's radius and the pour's clearance, mm.
const AT: (f64, f64) = (10.0, 5.0);
const DRILL_RADIUS: f64 = 1.0;
const CLEARANCE: f64 = 0.2;

/// A 20 x 10 mm GND pour on `layer` and a bare 2 mm mounting hole in its
/// middle.
fn holed(layer: &str) -> PcbBoard {
    let mut board = empty_board();
    board.outline = vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(0.0, 10.0)];
    board.nets = vec![NetDef {
        number: 1,
        name: "GND".into(),
    }];
    board.zones = vec![Zone {
        uuid: Uuid::from_u128(4416),
        fill_type: POUR_FILL.into(),
        clearance: CLEARANCE,
        outline: vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(0.0, 10.0)],
        ..zone(layer)
    }];
    let size = Point::new(2.0 * DRILL_RADIUS, 2.0 * DRILL_RADIUS);
    let hole = pad(
        "1",
        PadType::NpThru,
        PadShape::Circle,
        p(0.0, 0.0),
        size,
        &[],
    );
    let hole = drilled(hole, 2.0 * DRILL_RADIUS, "");
    let at = p(AT.0, AT.1);
    board
        .footprints
        .push(footprint(60, "H1", at, 0.0, "TopCopper", vec![hole]));
    board
}

/// The least distance from the hole's centre to any point of the pour's
/// copper rings in the fabrication fill.
fn nearest_fill(board: &PcbBoard) -> f64 {
    let extras = FabExtras::of_board(board);
    let regions = extras.zone_fills.iter();
    let rings = regions.flat_map(|r| std::iter::once(&r.outline).chain(&r.holes));
    let points: Vec<Point> = rings.flatten().copied().collect();
    assert!(!points.is_empty(), "the pour holds copper");
    (points.into_iter())
        .map(|at| (at.x - AT.0).hypot(at.y - AT.1))
        .fold(f64::INFINITY, f64::min)
}

/// The fill has a hole round the drill, no nearer than the drill plus the
/// clearance (less a nm of rounding). Before #4416 the bottom pour ran
/// over it: its nearest ring point was a board corner, about 11 mm away.
#[test]
fn the_fab_fill_keeps_its_clearance_from_a_bare_hole_on_either_side() {
    for layer in ["TopCopper", "BottomCopper"] {
        let nearest = nearest_fill(&holed(layer));
        assert!(
            nearest >= DRILL_RADIUS + CLEARANCE - 1e-6,
            "{layer}: copper {nearest} mm from the hole's centre"
        );
        assert!(nearest < 2.0, "{layer}: the fill rings the hole");
    }
}
