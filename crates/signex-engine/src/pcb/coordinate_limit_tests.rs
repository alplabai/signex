//! #4227: an edit that leaves a stored point past the board coordinate
//! limit is refused with nothing changed and no undo step; what was outside
//! before may stay, be edited in place, be deleted or be brought back
//! inside; undo, redo and a whole board put back are never refused.

use signex_types::pcb::{PcbBoard, Point};

use super::coordinate_limit::{LimitedPart, outside_limit};
use super::tests::{FP_A, SEG_1, board, id, snapshot};
use super::{BoardCommand, BoardCommandError, BoardEngine, BoardItem, BoardItemId};

const LIMIT: f64 = 1000.0;

fn limited(board: PcbBoard) -> BoardEngine {
    let mut engine = BoardEngine::new(board, 1);
    engine.set_coordinate_limit(Some(LIMIT));
    engine
}

fn move_fp_a(x: f64) -> BoardCommand {
    BoardCommand::MoveFootprint {
        footprint: id(FP_A),
        to: Point { x, y: 0.0 },
    }
}

/// Track SEG_1 with its end at `x`.
fn seg_1_ending_at(board: &PcbBoard, x: f64) -> BoardCommand {
    let mut segment = (board.segments.iter())
        .find(|segment| segment.uuid == id(SEG_1))
        .cloned()
        .expect("SEG_1");
    segment.end = Point { x, y: 0.0 };
    BoardCommand::ReplaceItems {
        items: vec![BoardItem::Segment(segment)],
    }
}

/// The board with SEG_1 ending at `x`, as a file can hold it.
fn board_with_seg_1_at(x: f64) -> PcbBoard {
    let mut board = board();
    let segment = (board.segments.iter_mut())
        .find(|segment| segment.uuid == id(SEG_1))
        .expect("SEG_1");
    segment.end = Point { x, y: 0.0 };
    board
}

#[test]
fn a_move_past_the_limit_is_refused_with_nothing_changed_and_no_step() {
    let mut engine = limited(board());
    let before = snapshot(engine.board());
    let revision = engine.revision();
    let refused = engine.execute(move_fp_a(LIMIT + 0.001)).unwrap_err();
    assert_eq!(
        refused,
        BoardCommandError::OutsideCoordinateLimit {
            part: LimitedPart::Item(BoardItemId::Footprint(id(FP_A))),
            limit_mm: LIMIT,
        }
    );
    assert!(refused.to_string().contains("1000 mm"), "{refused}");
    assert_eq!(snapshot(engine.board()), before);
    assert_eq!(engine.revision(), revision);
    assert!(!engine.can_undo());
    let on_the_limit = seg_1_ending_at(engine.board(), LIMIT);
    engine
        .execute(on_the_limit)
        .expect("on the limit is inside");
}

#[test]
fn an_engine_with_no_limit_checks_nothing() {
    let mut engine = BoardEngine::new(board(), 1);
    engine.execute(move_fp_a(LIMIT * 10.0)).expect("no limit");
}

#[test]
fn an_item_outside_from_the_file_may_stay_be_edited_in_place_or_come_back() {
    let start = board_with_seg_1_at(LIMIT * 2.0);
    let part = LimitedPart::Item(BoardItemId::Segment(id(SEG_1)));
    assert!(outside_limit(&start, LIMIT).contains_key(&part), "control");
    let mut engine = limited(start);

    // Another item's edit is not held up by it.
    engine.execute(move_fp_a(5.0)).expect("another edit");
    // A move that leaves it outside is refused.
    let further = seg_1_ending_at(engine.board(), LIMIT * 3.0);
    let refused = engine.execute(further).unwrap_err();
    assert!(matches!(
        refused,
        BoardCommandError::OutsideCoordinateLimit { part: p, .. } if p == part
    ));
    // Brought back inside, it is held to the limit from then on.
    let inside = seg_1_ending_at(engine.board(), 2.0);
    engine.execute(inside).expect("back inside");
    assert!(outside_limit(engine.board(), LIMIT).is_empty());
    // Undo puts it back outside, and redo again: neither is refused.
    assert!(engine.undo().unwrap().is_some());
    assert!(outside_limit(engine.board(), LIMIT).contains_key(&part));
    assert!(engine.redo().unwrap().is_some());
}

#[test]
fn deleting_an_item_outside_the_limit_is_not_refused() {
    let mut engine = limited(board_with_seg_1_at(-LIMIT * 2.0));
    let delete = BoardCommand::DeleteItems {
        items: vec![BoardItemId::Segment(id(SEG_1))],
    };
    engine.execute(delete).expect("a delete");
    assert!(outside_limit(engine.board(), LIMIT).is_empty());
}

#[test]
fn a_whole_board_put_back_is_not_held_to_the_limit() {
    let mut engine = limited(board());
    let whole = BoardCommand::ReplaceBoard {
        board: Box::new(board_with_seg_1_at(LIMIT * 2.0)),
    };
    engine.execute(whole).expect("a revision put back");
}

/// FP_A's silkscreen line ends 2.5 mm right of it in its own frame, about
/// 1.54 mm right once turned by its 33.3 degrees: with the part 0.5 mm
/// inside the limit, the line's end is past it.
#[test]
fn a_footprint_drawing_placed_past_the_limit_counts() {
    let mut engine = limited(board());
    let refused = engine.execute(move_fp_a(LIMIT - 0.5)).unwrap_err();
    assert!(matches!(
        refused,
        BoardCommandError::OutsideCoordinateLimit {
            part: LimitedPart::Item(BoardItemId::Footprint(_)),
            ..
        }
    ));
    engine
        .execute(move_fp_a(LIMIT - 2.0))
        .expect("all of it inside");
}

#[test]
fn the_origin_counts() {
    let mut options = board().options;
    options.origin.at = Point {
        x: 0.0,
        y: LIMIT * 2.0,
    };
    let mut engine = limited(board());
    let refused = engine
        .execute(BoardCommand::SetBoardOptions {
            options: Box::new(options),
        })
        .unwrap_err();
    assert!(matches!(
        refused,
        BoardCommandError::OutsideCoordinateLimit {
            part: LimitedPart::Origin,
            ..
        }
    ));
}
