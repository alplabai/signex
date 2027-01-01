//! #4419 (Caner, 2026-12-30: pours keep their clearance from keepouts):
//! the fabrication fill of a pour stops the pour's clearance short of a
//! keepout on its layer, so no copper is drawn up to the keepout's edge.

use signex_types::pcb::{NetDef, PcbBoard, Point, Zone};
use signex_types::zone_keepout::KEEPOUT_FILL;
use signex_types::zone_pour::POUR_FILL;
use uuid::Uuid;

use super::fixture::{empty_board, p};
use super::zone;
use crate::fab::FabExtras;

/// The keepout's square and the pour's clearance, mm.
const KEEPOUT: (f64, f64, f64, f64) = (8.0, 4.0, 12.0, 6.0);
const CLEARANCE: f64 = 0.3;

/// A 20 x 10 mm GND pour on the top copper with a top-copper keepout in its
/// middle.
fn kept_out() -> PcbBoard {
    let mut board = empty_board();
    board.outline = vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(0.0, 10.0)];
    board.nets = vec![NetDef {
        number: 1,
        name: "GND".into(),
    }];
    let (x0, y0, x1, y1) = KEEPOUT;
    board.zones = vec![
        Zone {
            uuid: Uuid::from_u128(4419),
            fill_type: POUR_FILL.into(),
            clearance: CLEARANCE,
            outline: vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(0.0, 10.0)],
            ..zone("TopCopper")
        },
        Zone {
            uuid: Uuid::from_u128(4420),
            net: 0,
            net_name: String::new(),
            fill_type: KEEPOUT_FILL.into(),
            outline: vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)],
            ..zone("TopCopper")
        },
    ];
    board
}

/// How far `at` lies from the keepout's square, mm.
fn from_keepout(at: Point) -> f64 {
    let (x0, y0, x1, y1) = KEEPOUT;
    let dx = (x0 - at.x).max(at.x - x1).max(0.0);
    let dy = (y0 - at.y).max(at.y - y1).max(0.0);
    dx.hypot(dy)
}

/// Every ring point of the fab fill is at least the clearance (less a nm of
/// rounding) from the keepout, and the ring round it hugs that gap. Before
/// #4419 the fill's hole was the keepout's own square, 0 mm from it.
#[test]
fn the_fab_fill_keeps_the_pours_clearance_from_a_keepout() {
    let extras = FabExtras::of_board(&kept_out());
    let regions = extras.zone_fills.iter();
    let rings = regions.flat_map(|r| std::iter::once(&r.outline).chain(&r.holes));
    let points: Vec<Point> = rings.flatten().copied().collect();
    assert!(!points.is_empty(), "the pour holds copper");
    let nearest = (points.into_iter())
        .map(from_keepout)
        .fold(f64::INFINITY, f64::min);
    assert!(
        nearest >= CLEARANCE - 1e-6,
        "copper {nearest} mm from the keepout"
    );
    assert!(nearest < CLEARANCE + 0.05, "the fill rings the keepout");
}
