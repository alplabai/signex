//! #4540: an edit that reaches a pour holding its source file's fill drops
//! that stored copper in the edit's own undo step; an edit that does not
//! leaves it. Repour drops it too, on a locked pour as well, in one step.

use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Point};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_source_fill::SourceFillPiece;
use uuid::Uuid;

use crate::pcb::tests::{SEG_3, ZONE_1, board, id};
use crate::pcb::{BoardCommand, BoardEngine, BoardItemId, item_move, pour_edit};

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]
}

fn stored(x0: f64, y0: f64) -> Vec<SourceFillPiece> {
    vec![SourceFillPiece {
        outline: rect(x0 + 1.0, y0 + 1.0, x0 + 4.0, y0 + 4.0),
        holes: Vec::new(),
    }]
}

const SECOND: u128 = 0x302;

/// The test board with its zone a marked pour over (35,5)..(45,15) on the
/// bottom copper, and a second marked pour over (35,20)..(45,29), both far
/// from every other item. `SEG_3` runs on the bottom copper at (2,0)..(3,0).
fn marked() -> PcbBoard {
    let mut b = board();
    let zone = &mut b.zones[0];
    zone.fill_type = POUR_FILL.into();
    zone.outline = rect(35.0, 5.0, 45.0, 15.0);
    zone.clearance = 0.3;
    zone.source_fill = Some(stored(35.0, 5.0));
    let mut second = zone.clone();
    second.uuid = Uuid::from_u128(SECOND);
    second.outline = rect(35.0, 20.0, 45.0, 29.0);
    second.source_fill = Some(stored(35.0, 20.0));
    b.zones.push(second);
    b
}

fn moved_track(engine: &mut BoardEngine, by: Point) {
    let ids = BTreeSet::from([BoardItemId::Segment(id(SEG_3))]);
    let commands = item_move::move_items(engine.board(), &ids, by).expect("a move");
    engine.execute_batch(commands).expect("applies");
}

fn marks(engine: &BoardEngine) -> Vec<bool> {
    let zones = &engine.board().zones;
    zones
        .iter()
        .map(|zone| zone.source_fill.is_some())
        .collect()
}

#[test]
fn a_move_far_from_the_marked_pours_keeps_their_stored_fill() {
    let mut engine = BoardEngine::new(marked(), 1);
    moved_track(&mut engine, Point::new(1.0, 1.0));
    assert_eq!(marks(&engine), [true, true]);
    assert_eq!(engine.undo_len(), 1);
}

#[test]
fn a_move_into_a_marked_pour_drops_its_fill_in_the_same_step() {
    let b = marked();
    let mut engine = BoardEngine::new(b.clone(), 1);
    moved_track(&mut engine, Point::new(38.0, 10.0));
    assert_eq!(marks(&engine), [false, true], "only the pour it reached");
    assert_eq!(engine.undo_len(), 1, "one step");
    engine.undo().expect("undo").expect("a step");
    assert_eq!(*engine.board(), b, "one undo puts the fill back too");
    engine.redo().expect("redo").expect("a step");
    assert_eq!(marks(&engine), [false, true]);
}

/// A locked pour is reached too: its stored fill is fill state.
#[test]
fn a_move_into_a_locked_marked_pour_drops_its_fill() {
    let mut b = marked();
    b.zones[0].locked = true;
    let mut engine = BoardEngine::new(b, 1);
    moved_track(&mut engine, Point::new(38.0, 10.0));
    assert_eq!(marks(&engine), [false, true]);
    assert!(engine.board().zones[0].locked);
}

/// Locking a marked pour changes nothing its fill reads, so it keeps it.
#[test]
fn locking_a_marked_pour_keeps_its_stored_fill() {
    let mut engine = BoardEngine::new(marked(), 1);
    let lock = BoardCommand::SetItemsLocked {
        items: vec![(BoardItemId::Zone(id(ZONE_1)), true)],
    };
    engine.execute(lock).expect("locks");
    assert_eq!(marks(&engine), [true, true]);
}

#[test]
fn repour_drops_the_stored_fill_of_a_locked_pour_in_one_step() {
    let mut b = marked();
    b.zones[0].locked = true;
    b.zones[1].unfilled = true;
    let mut engine = BoardEngine::new(b.clone(), 1);
    let named = [id(ZONE_1)];
    let one = pour_edit::refill_pours(engine.board(), Some(&named[..])).expect("one");
    engine.execute(one).expect("a locked pour repours");
    assert_eq!(marks(&engine), [false, true], "only the named pour");
    let rest = pour_edit::refill_pours(engine.board(), None).expect("the other");
    engine.execute(rest).expect("applies");
    let zones = &engine.board().zones;
    assert!(zones.iter().all(|z| z.source_fill.is_none() && !z.unfilled));
    assert!(pour_edit::refill_pours(engine.board(), None).is_none());
    engine.undo().expect("undo").expect("a step");
    engine.undo().expect("undo").expect("a step");
    assert_eq!(*engine.board(), b, "each was a single step");
}

/// #4575: a DRC waiver is not read by the fill, so the step that stores it
/// keeps every stored fill.
#[test]
fn a_drc_waiver_keeps_every_stored_fill() {
    let mut engine = BoardEngine::new(marked(), 1);
    let mut options = engine.board().options.clone();
    let waiver = signex_types::pcb_options::DrcWaiver {
        key: "k".into(),
        rule: "builtin::clearance".into(),
        note: "accepted".into(),
        fingerprint: String::new(),
        author: String::new(),
    };
    options.drc_waivers.push(waiver);
    let options = Box::new(options);
    let command = BoardCommand::SetBoardOptions { options };
    engine.execute(command).expect("applies");
    assert_eq!(marks(&engine), [true, true]);
}

/// A copy of the marked pour pasted `at` onto `target`, and the pasted pour.
fn pasted_pour(target: &PcbBoard, at: Point) -> (PcbBoard, signex_types::pcb::Zone) {
    let source = marked();
    let items = [BoardItemId::Zone(source.zones[0].uuid)];
    let copy = crate::pcb::BoardClipboard::copy(&source, &items, 0.0)
        .expect("copies")
        .expect("holds the pour");
    let mut next = 0x900_u128;
    let mut new_id = || {
        next += 1;
        Uuid::from_u128(next)
    };
    let (command, ids) = copy
        .paste_command(target, at, &mut new_id, &mut |_: &str| None)
        .expect("pastes");
    let mut engine = BoardEngine::new(target.clone(), 1);
    engine.execute(command).expect("applies");
    let [BoardItemId::Zone(pasted)] = ids[..] else {
        panic!("one pour pasted: {ids:?}");
    };
    let board = engine.board().clone();
    let zone = (board.zones.iter().find(|z| z.uuid == pasted)).expect("on the board");
    let zone = zone.clone();
    (board, zone)
}

/// #4575: a pasted pour never brings the stored copper of the place it was
/// copied from, on the same board or on one with no marked pour.
#[test]
fn a_pasted_pour_carries_no_stored_fill() {
    let (board, pasted) = pasted_pour(&marked(), Point::new(20.0, 10.0));
    assert!(pasted.source_fill.is_none(), "same board");
    let kept = (board.zones.iter()).filter(|z| z.source_fill.is_some());
    assert_eq!(kept.count(), 2, "the copied pours keep theirs");
    let (_, pasted) = pasted_pour(&board_without_marks(), Point::new(20.0, 10.0));
    assert!(pasted.source_fill.is_none(), "a board with no marked pour");
}

fn board_without_marks() -> PcbBoard {
    let mut b = marked();
    b.zones.iter_mut().for_each(|z| z.source_fill = None);
    b
}

/// Repour does not pour a shelved pour, so it keeps its stored fill.
#[test]
fn repour_leaves_a_shelved_marked_pour_as_it_is() {
    let mut b = marked();
    b.zones[0].shelved = true;
    b.zones[1].source_fill = None;
    assert!(pour_edit::refill_pours(&b, None).is_none());
}
