//! #3971: the fills of an earlier board revision follow their pours to the
//! index each has now.

use std::borrow::Cow;

use super::super::{Unfilled, zone_fills};
use crate::tool_fixture::{empty_board, zone};
use signex_types::pcb::{PcbBoard, Zone};
use signex_types::zone_pour::POUR_FILL;

fn pour(n: u128, rect: (f64, f64, f64, f64)) -> Zone {
    Zone {
        clearance: 0.2,
        ..zone(n, 1, POUR_FILL, rect)
    }
}

/// Three pours side by side.
fn three_pours() -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(pour(1, (0.0, 0.0, 10.0, 10.0)));
    board.zones.push(pour(2, (20.0, 0.0, 30.0, 10.0)));
    board.zones.push(pour(3, (40.0, 0.0, 50.0, 10.0)));
    board
}

#[test]
fn fills_of_the_same_zone_order_are_borrowed() {
    let board = three_pours();
    let fills = zone_fills(&board);
    assert_eq!(fills.iter().count(), 3, "every pour fills");
    assert!(matches!(fills.laid_on(&board), Cow::Borrowed(_)));
}

#[test]
fn a_removed_pour_drops_out_and_the_later_ones_move_up() {
    let board = three_pours();
    let fills = zone_fills(&board);
    let mut after = board.clone();
    after.zones.remove(0);
    let laid = fills.laid_on(&after);
    let moved: Vec<_> = laid.iter().map(|f| (f.index, f.zone)).collect();
    assert_eq!(moved, [(0, after.zones[0].uuid), (1, after.zones[1].uuid)]);
    assert_eq!(
        laid.of(0).map(|f| &f.pieces),
        fills.of(1).map(|f| &f.pieces)
    );
    assert_eq!(
        laid.of(1).map(|f| &f.pieces),
        fills.of(2).map(|f| &f.pieces)
    );
    assert!(laid.of(2).is_none());
}

#[test]
fn reordered_pours_keep_their_own_copper() {
    let board = three_pours();
    let fills = zone_fills(&board);
    let mut after = board.clone();
    after.zones.reverse();
    let laid = fills.laid_on(&after);
    for (index, zone) in after.zones.iter().enumerate() {
        let fill = laid.of(index).expect("each pour keeps a fill");
        assert_eq!(fill.zone, zone.uuid);
    }
    assert_eq!(
        laid.of(0).map(|f| &f.pieces),
        fills.of(2).map(|f| &f.pieces)
    );
}

/// A pour added since has no fill yet (outline only); the others keep
/// theirs at the index each moved to.
#[test]
fn an_added_pour_has_no_fill_and_the_others_move_down() {
    let board = three_pours();
    let fills = zone_fills(&board);
    let mut after = board.clone();
    after.zones.insert(0, pour(4, (60.0, 0.0, 70.0, 10.0)));
    let laid = fills.laid_on(&after);
    assert!(laid.of(0).is_none(), "the new pour is not filled");
    assert_eq!(laid.unfilled(0), None, "nor said unfilled");
    for (index, zone) in after.zones.iter().enumerate().skip(1) {
        let fill = laid.of(index).expect("an old pour keeps its fill");
        assert_eq!(fill.zone, zone.uuid);
        assert_eq!(Some(&fill.pieces), fills.of(index - 1).map(|f| &f.pieces));
    }
}

/// An unfilled entry follows its pour to its new index too.
#[test]
fn an_unfilled_pour_keeps_its_reason_at_its_new_index() {
    let mut board = three_pours();
    board.zones[1].unfilled = true;
    let fills = zone_fills(&board);
    assert_eq!(fills.unfilled(1), Some(Unfilled::UntilRepour));
    let mut after = board.clone();
    after.zones.remove(0);
    let laid = fills.laid_on(&after);
    assert_eq!(laid.unfilled(0), Some(Unfilled::UntilRepour));
    assert_eq!(
        laid.unfilled_pours(),
        [(0, after.zones[0].uuid, Unfilled::UntilRepour)]
    );
    assert!(laid.of(0).is_none(), "still no copper");
    assert_eq!(laid.of(1).map(|f| f.zone), Some(after.zones[1].uuid));
}
