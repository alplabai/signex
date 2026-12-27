//! #4138: a board's fills filled in parts, finished in any order, are the
//! fills of filling its pours one after the other.

use signex_types::pcb::Zone;
use signex_types::zone_pour::POUR_FILL;

use super::*;
use crate::tool_fixture::{empty_board, pad_part, via, zone};
use crate::zone_fill::zone_fills;

const LAYERS: [&str; 3] = ["TopCopper", "Inner1Copper", "BottomCopper"];

fn pour(n: u128, net: u32, priority: u32, layer: &str, rect: (f64, f64, f64, f64)) -> Zone {
    Zone {
        priority,
        layer: layer.into(),
        clearance: 0.2,
        ..zone(n, net, POUR_FILL, rect)
    }
}

/// On each of three layers a net-1 plane and a net-2 pour of a higher
/// priority inside it, listed so that board order, fill order and layer
/// order all differ; with an unfilled pour on two of them.
fn layered_board() -> PcbBoard {
    let mut board = empty_board();
    for (n, layer) in (1..).zip(LAYERS) {
        let plane = pour(n, 1, 0, layer, (0.0, 0.0, 20.0, 20.0));
        board.zones.push(plane);
    }
    for (n, layer) in (11..).zip(LAYERS.into_iter().rev()) {
        let inset = 2.0 + (n as f64 - 11.0);
        let inner = pour(n, 2, 5, layer, (inset, inset, 10.0, 10.0));
        board.zones.push(inner);
    }
    for (n, layer) in [(21, "TopCopper"), (22, "BottomCopper")] {
        board.zones.push(Zone {
            unfilled: true,
            ..pour(n, 3, 9, layer, (12.0, 12.0, 15.0, 15.0))
        });
    }
    board.vias.push(via(30, (16.0, 5.0), 0.8, 3));
    board.footprints.push(pad_part(40, (5.0, 16.0), 1.0, 3));
    board
}

/// The fills of `board` one pour after the other in the whole board's fill
/// order, every pour seeing every fill before it: how the fills were made
/// before they were split by layer.
fn filled_as_one_chain(board: &PcbBoard) -> ZoneFills {
    let whole = FillPlan {
        board,
        inside: board_area(board),
        chains: vec![pour_fill_order(board)],
        pockets: true,
        as_made: false,
        edge_gaps: EdgeGaps::none(),
    };
    whole.fill_here()
}

#[test]
fn a_part_holds_the_pours_of_one_layer_in_fill_order() {
    let board = layered_board();
    let plan = FillPlan::new(&board);
    let mut parts = plan.chains.clone();
    parts.sort();
    let by_priority = [vec![4, 1], vec![6, 5, 0], vec![7, 3, 2]];
    assert_eq!(parts, by_priority);
}

#[test]
fn the_layers_filled_apart_are_the_whole_board_filled_in_order() {
    let board = layered_board();
    let whole = filled_as_one_chain(&board);
    assert_eq!(whole.iter().count(), 6);
    assert_eq!(whole.unfilled_pours().len(), 2);
    assert_eq!(zone_fills(&board), whole);
}

#[test]
fn the_order_the_parts_finish_in_does_not_change_the_fills() {
    let board = layered_board();
    let plan = FillPlan::new(&board);
    let done: Vec<ChainFills> = plan.chains().map(|chain| chain.fill()).collect();
    let whole = filled_as_one_chain(&board);
    for turn in 0..done.len() {
        let mut parts = done.clone();
        parts.rotate_left(turn);
        assert_eq!(plan.join(parts.clone()).as_ref(), Ok(&whole));
        parts.reverse();
        assert_eq!(plan.join(parts).as_ref(), Ok(&whole));
    }
}

/// Workers whose last job ends first, as when the first layer is the slow one.
struct LastFirst;

impl Workers for LastFirst {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        (0..count).rev().for_each(job);
    }
}

#[test]
fn the_workers_that_fill_the_board_do_not_change_the_fills() {
    let board = layered_board();
    let plan = FillPlan::new(&board);
    let whole = filled_as_one_chain(&board);
    assert_eq!(plan.fill_on(&crate::OneWorker).as_ref(), Ok(&whole));
    assert_eq!(plan.fill_on(&LastFirst).as_ref(), Ok(&whole));
}

#[test]
fn a_part_with_no_result_is_an_error_not_a_board_without_that_copper() {
    let board = layered_board();
    let plan = FillPlan::new(&board);
    let arrived = plan.chains().skip(1).map(|chain| chain.fill());
    let lost_one = MissingFills { missing: 1, of: 3 };
    assert_eq!(plan.join(arrived), Err(lost_one));
}

#[test]
fn a_board_with_no_pour_has_no_part_and_no_fill() {
    let board = empty_board();
    let plan = FillPlan::new(&board);
    assert_eq!(plan.chains().len(), 0);
    assert_eq!(plan.join([]), Ok(ZoneFills::default()));
}
