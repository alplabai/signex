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

/// Every via reaches both faces.
fn both(_: &Via) -> (bool, bool) {
    (true, true)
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
    assert_eq!(vias_covered_without_tenting_cell(&reopened(board), both), 0);
    assert_eq!(vias_covered_without_tenting_cell(&empty_board(), both), 0);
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

    assert_eq!(vias_covered_without_tenting_cell(&read, both), 3);
}

/// A side the via does not reach had no opening before #4469 either, so
/// an own expansion there is not counted.
#[test]
fn a_side_the_via_does_not_reach_is_not_counted() {
    let mut board = empty_board();
    let rule = side(MaskExpansion::Rule, true);
    board.vias.push(via(1, rule, side(OWN, true)));
    board.vias.push(via(2, side(OWN, true), side(OWN, true)));
    let read = reopened(board);
    let top_only = |_: &Via| (true, false);

    assert_eq!(vias_covered_without_tenting_cell(&read, top_only), 1);
    assert_eq!(
        vias_covered_without_tenting_cell(&read, |_| (false, false)),
        0
    );
}

/// An empty tenting cell, as an older file may hold, reads covered and is
/// taken out of the row, so it counts like no cell at all.
#[test]
fn an_empty_tenting_cell_counts_like_no_cell() {
    let mut cells = crate::format::UnknownColumns::default();
    cells.set("solder_mask_top", "50000".to_string());
    cells.set("tented_top", String::new());
    let mut old = via(
        1,
        side(MaskExpansion::Rule, true),
        side(MaskExpansion::Rule, true),
    );
    old.attributes = super::pcb_row_columns::take_via_cells(&mut cells, "vias", 0).expect("read");
    old.unknown_columns = cells;
    assert!(old.attributes.top.tented);
    assert!(old.attributes.top.expansion.manual_mm().is_some());
    assert!(old.unknown_columns.get("tented_top").is_none());
    let mut board = empty_board();
    board.vias.push(old);

    assert_eq!(vias_covered_without_tenting_cell(&board, both), 1);
}
