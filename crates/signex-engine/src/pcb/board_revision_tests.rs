//! #3915: a board's state at a revision, read from its history, and the
//! whole board put back as one undo step.

use signex_types::pcb::Point;

use super::tests::{FP_A, SEG_2, board, id};
use super::{BoardAtRevisionError, BoardCommand, BoardEngine, BoardItemId, BoardPatchKind};

fn move_a(x: f64) -> BoardCommand {
    BoardCommand::MoveFootprint {
        footprint: id(FP_A),
        to: Point { x, y: 0.0 },
    }
}

fn delete_seg_2() -> BoardCommand {
    BoardCommand::DeleteItems {
        items: vec![BoardItemId::Segment(id(SEG_2))],
    }
}

#[test]
fn the_board_at_a_revision_is_the_state_the_newest_step_at_or_below_it_left() {
    let mut engine = BoardEngine::new(board(), 10);
    let start = engine.revision();
    engine.execute(move_a(5.0)).unwrap();
    let moved = engine.board().clone();
    let after_move = engine.revision();
    engine.execute(delete_seg_2()).unwrap();

    assert_eq!(engine.board_at_revision(engine.revision()), Ok(None));
    assert_eq!(engine.board_at_revision(after_move), Ok(Some(moved)));
    assert_eq!(engine.board_at_revision(start), Ok(Some(board())));
    assert_eq!(engine.undo_len(), 2, "reading changes no history");
}

#[test]
fn a_revision_older_than_the_kept_steps_is_dropped() {
    let mut engine = BoardEngine::new(board(), 10);
    engine.set_undo_depth(1);
    let start = engine.revision();
    engine.execute(move_a(5.0)).unwrap();
    engine.execute(move_a(7.0)).unwrap();
    assert_eq!(
        engine.board_at_revision(start),
        Err(BoardAtRevisionError::Dropped)
    );
    assert_eq!(engine.board_at_revision(engine.revision()), Ok(None));
}

#[test]
fn the_whole_board_is_put_back_as_one_step_that_undo_reverses() {
    let mut engine = BoardEngine::new(board(), 10);
    let start = engine.revision();
    engine.execute(move_a(5.0)).unwrap();
    engine.execute(delete_seg_2()).unwrap();
    let edited = engine.board().clone();
    let mut old = engine.board_at_revision(start).unwrap().unwrap();
    // The live id stays, as an undo keeps it.
    old.uuid = uuid::Uuid::from_u128(77);

    let patch = engine
        .execute(BoardCommand::ReplaceBoard {
            board: Box::new(old),
        })
        .unwrap();
    assert_eq!(patch.kind, BoardPatchKind::BoardReplaced);
    assert_eq!(engine.board(), &board());
    assert_eq!(engine.undo_len(), 3, "one step");

    assert!(engine.undo().unwrap().is_some());
    assert_eq!(engine.board(), &edited, "one undo brings the edits back");
    assert!(engine.redo().unwrap().is_some());
    assert_eq!(engine.board(), &board());
}
