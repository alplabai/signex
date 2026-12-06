//! #3499: on a copper layer whose ring Remove Unused Pad Shapes took off, a
//! via or through-hole pad has no flash at all. The plated barrel comes
//! from the drill and plating; a drill-sized flash would read as a pad with
//! no annular ring. ODB++ and IPC-2581 read the same images.

use pcb_geom::{PointNm, layer_bit, pieces_on, via_pieces_full, zone_fills};
use signex_types::pcb::{LayerDef, PcbBoard};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::zone_pour::POUR_FILL;

use super::fixture::{fixture_board, p};
use super::{file, generated, zone};

fn inner(id: u8) -> LayerDef {
    LayerDef {
        id,
        name: format!("Inner{id}Copper"),
        layer_type: "signal".into(),
        display_name: String::new(),
    }
}

/// The fixture on four layers, the VCC via (0.6 mm on a 0.3 mm drill) and
/// the GND pin J1 (1.6 mm on 0.8 mm) with Inner 1 removed, and a GND pour
/// on Inner 1 round the via, 0.1 mm clearance.
fn bare_on_inner1() -> PcbBoard {
    let mut board = fixture_board();
    board.layers.extend([inner(1), inner(2)]);
    board.vias[0].removed_rings = vec!["Inner1Copper".into()];
    board.footprints[1].pads[0].removed_rings = vec!["Inner1Copper".into()];
    let mut pour = zone("Inner1Copper");
    pour.fill_type = POUR_FILL.into();
    pour.clearance = 0.1;
    pour.outline = vec![p(12.0, 2.0), p(18.0, 2.0), p(18.0, 7.0), p(12.0, 7.0)];
    board.zones.push(pour);
    board
}

#[test]
fn a_removed_inner_ring_is_not_flashed_and_a_kept_one_is() {
    let set = generated(&bare_on_inner1());
    let inner1 = file(&set, "fab-copper-l2.gbr").unwrap_or_default();
    for aperture in ["C,0.6*%", "C,1.6*%", "C,0.3*%", "C,0.8*%"] {
        assert!(
            !inner1.contains(aperture),
            "{aperture} on Inner 1: {inner1}"
        );
    }
    assert!(!inner1.contains("D03*"), "no flash on Inner 1: {inner1}");
    let inner2 = file(&set, "fab-copper-l3.gbr").expect("Inner 2 copper");
    assert!(inner2.contains("C,0.6*%"), "the via's ring: {inner2}");
    assert!(inner2.contains("C,1.6*%"), "the pin's ring: {inner2}");
}

/// The counter-case: in the same geometry the GND pour fills where the
/// via's old ring was, so had that ring been flashed it would short the
/// pour to VCC; the test above would catch it.
#[test]
fn the_old_ring_would_overlap_the_pour_on_inner1() {
    let board = bare_on_inner1();
    let fills = zone_fills(&board);
    let fill = fills.of(board.zones.len() - 1).expect("the pour is filled");
    // 0.28 mm right of the via: past its barrel's clearance (0.25 mm),
    // inside its old ring (0.3 mm).
    let near = PointNm::from_mm(p(15.28, 5.0), "near").expect("a point");
    assert!(fill.pieces.iter().any(|piece| piece.contains_point(near)));
    let inner1 = CopperLayer::Inner(InnerCopper::new(1).expect("inner"));
    let full = via_pieces_full(&board.vias[0]).expect("pieces");
    assert!(pieces_on(full, 1 << layer_bit(inner1)).any(|ring| ring.contains(near, 0)));
}
