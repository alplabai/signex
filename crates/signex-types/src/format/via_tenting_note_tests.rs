//! #4486: the vias of a board read from a file whose side has its own mask
//! expansion and no tenting cell, the sides that were open before #4469
//! and read as covered since. A side marked open, one with a kept tenting
//! cell, and one that follows the rule are not counted.

use uuid::Uuid;

use crate::format::tests::empty_board;
use crate::format::*;
use crate::pcb::{PcbBoard, Point, Via, ViaAttributes, ViaType};
use crate::pcb_route_attrs::{MaskExpansion, ViaMaskSide};

const OWN: MaskExpansion = MaskExpansion::Manual { mm: 0.05 };

fn side(expansion: MaskExpansion, tented: bool) -> ViaMaskSide {
    ViaMaskSide { expansion, tented }
}

fn via(n: u128, top: ViaMaskSide, bottom: ViaMaskSide) -> Via {
    Via {
        uuid: Uuid::from_u128(0x4486_0000 + n),
        position: Point::new(n as f64, 2.0),
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        via_type: ViaType::Through,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        attributes: ViaAttributes {
            top,
            bottom,
            ..ViaAttributes::default()
        },
        unknown_columns: Default::default(),
    }
}

/// `board` written and read back, as a board is opened.
fn reopened(board: PcbBoard) -> PcbBoard {
    let text = SnxPcb::new(board).write_string().expect("written");
    SnxPcb::parse(&text).expect("read back").board
}

#[test]
fn a_board_with_no_such_side_counts_none() {
    let mut board = empty_board();
    let rule = side(MaskExpansion::Rule, true);
    board.vias.push(via(1, rule, rule));
    board.vias.push(via(2, side(OWN, false), rule));
    assert_eq!(vias_covered_without_tenting_cell(&reopened(board)), 0);
    assert_eq!(vias_covered_without_tenting_cell(&empty_board()), 0);
}

#[test]
fn a_covered_side_with_its_own_expansion_and_no_cell_counts_its_via_once() {
    let mut board = empty_board();
    let rule = side(MaskExpansion::Rule, true);
    // Counted: an own expansion on a side with no tenting cell.
    board.vias.push(via(1, side(OWN, true), rule));
    board.vias.push(via(2, rule, side(OWN, true)));
    // Both sides: one via.
    board.vias.push(via(3, side(OWN, true), side(OWN, true)));
    // Not counted: marked open, so its cell says `false`.
    board.vias.push(via(4, side(OWN, false), rule));
    // Not counted: an old `true` cell is kept as read.
    let mut kept = via(5, side(OWN, true), rule);
    (kept.unknown_columns).set("tented_top", "true".to_string());
    board.vias.push(kept);

    let read = reopened(board);

    assert_eq!(vias_covered_without_tenting_cell(&read), 3);
}
