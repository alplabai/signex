use signex_types::pcb::{LayerSizes, MaskExpansion, ViaType};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::pcb_pad_mask::MaskValue;

use super::*;
use crate::tool_fixture::{empty_board, via};

const TOP: CopperLayer = CopperLayer::Top;
const BOTTOM: CopperLayer = CopperLayer::Bottom;

/// A 0.6 mm via with a 0.3 mm drill, open on both sides.
fn open_via() -> Via {
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.attributes.top.tented = false;
    v.attributes.bottom.tented = false;
    v
}

fn diameter(board: &PcbBoard, v: &Via, face: CopperLayer) -> Option<f64> {
    via_mask_opening(board, v, face).map(|o| o.diameter_mm)
}

#[test]
fn a_via_with_no_mask_settings_opens_nothing() {
    let board = empty_board();
    let v = via(1, (0.0, 0.0), 0.6, 1);
    assert_eq!(diameter(&board, &v, TOP), None);
    assert_eq!(diameter(&board, &v, BOTTOM), None);
}

#[test]
fn an_open_side_opens_at_the_vias_diameter_there() {
    let board = empty_board();
    let mut v = open_via();
    assert_eq!(diameter(&board, &v, TOP), Some(0.6));
    let inner = CopperLayer::Inner(InnerCopper::new(1).expect("inner 1"));
    assert_eq!(
        diameter(&board, &v, inner),
        None,
        "inner copper has no mask"
    );
    v.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: 0.8,
        middle: 0.5,
        bottom: 0.7,
    });
    assert_eq!(diameter(&board, &v, TOP), Some(0.8));
    assert_eq!(diameter(&board, &v, BOTTOM), Some(0.7));
}

#[test]
fn the_expansion_is_the_sides_own_else_the_boards_rule() {
    let mut board = empty_board();
    board.options.mask_expansion.solder = MaskValue::Length { mm: 0.05 };
    let mut v = open_via();
    v.attributes.bottom.expansion = MaskExpansion::Manual { mm: 0.1 };
    let top = via_mask_opening(&board, &v, TOP).expect("the top opens");
    assert!((top.diameter_mm - 0.7).abs() < 1e-12, "{top:?}");
    assert!((top.edge_growth_mm() - 0.05).abs() < 1e-12, "{top:?}");
    let bottom = diameter(&board, &v, BOTTOM).expect("the bottom opens");
    assert!((bottom - 0.8).abs() < 1e-12, "its own 0.1 beats the rule");
    board.options.mask_expansion.solder = MaskValue::Percent { pct: -100.0 };
    assert_eq!(diameter(&board, &v, TOP), None, "shrunk to nothing");
}

#[test]
fn the_hole_edge_and_a_removed_ring_measure_from_the_drill() {
    let board = empty_board();
    let mut v = open_via();
    v.attributes.top.expansion = MaskExpansion::Manual { mm: 0.1 };
    v.attributes.from_hole_edge = true;
    let top = via_mask_opening(&board, &v, TOP).expect("the top opens");
    assert_eq!(top.base_mm, 0.3);
    assert!((top.diameter_mm - 0.5).abs() < 1e-12, "{top:?}");
    v.attributes.from_hole_edge = false;
    v.removed_rings = vec!["BottomCopper".into()];
    assert_eq!(diameter(&board, &v, BOTTOM), Some(0.3), "the bare barrel");
    let top = via_mask_opening(&board, &v, TOP).expect("the top opens");
    assert_eq!(top.base_mm, 0.6, "the top ring stays");
}

#[test]
fn a_blind_via_opens_only_the_outer_side_it_reaches() {
    let board = empty_board();
    let mut v = open_via();
    v.via_type = ViaType::Blind;
    v.layers = vec!["TopCopper".into(), "Inner1Copper".into()];
    assert_eq!(diameter(&board, &v, TOP), Some(0.6));
    assert_eq!(diameter(&board, &v, BOTTOM), None);
}
