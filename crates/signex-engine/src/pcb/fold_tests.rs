//! #4166: a joining command's steps fold into its group's newest step, so
//! a group costs one step of the undo depth.

use signex_types::pcb::Point;

use super::super::tests::{FP_A, board, id};
use super::super::{BoardAtRevisionError, BoardCommand, BoardEngine};
use super::FoldRefusal;
use crate::UndoGroupId;
use crate::provenance::step_mark;

const GROUP: UndoGroupId = UndoGroupId::new(9);

fn move_to(x: f64) -> BoardCommand {
    BoardCommand::MoveFootprint {
        footprint: id(FP_A),
        to: Point { x, y: x / 3.0 },
    }
}

fn x_of(e: &BoardEngine) -> f64 {
    let footprint = e.board().footprints.iter().find(|f| f.uuid == id(FP_A));
    footprint.expect("the footprint").position.x
}

/// The group's step, labelled `group`.
fn grouped(e: &mut BoardEngine, x: f64) {
    e.execute_grouped(vec![move_to(x)], "group", e.revision(), GROUP)
        .unwrap();
}

/// One joining command: the depth held, its step, the fold, the depth back.
fn join(e: &mut BoardEngine, x: f64, label: &str) -> Result<usize, FoldRefusal> {
    let mark = step_mark();
    e.hold_depth_for_join();
    e.execute_labelled(vec![move_to(x)], label, e.revision())
        .unwrap();
    let folded = e.fold_steps_into_group(mark, GROUP);
    e.release_join_depth();
    folded
}

#[test]
fn joined_commands_fold_into_one_step_that_undoes_and_redoes_whole() {
    let mut e = BoardEngine::new(board(), 10);
    let start = x_of(&e);
    grouped(&mut e, 1.0);
    assert_eq!(join(&mut e, 2.0, "second"), Ok(1));
    assert_eq!(join(&mut e, 3.0, "third"), Ok(1));

    assert_eq!(e.undo_len(), 1, "one step for the three commands");
    assert_eq!(e.undo_group_top_len(GROUP), 1);
    assert_eq!(e.undo_label(), Some("group"), "the group is named once");
    let rows = e.applied_rows_since(0);
    let labels: Vec<Option<&str>> = rows.iter().map(|r| r.label.as_deref()).collect();
    assert_eq!(labels, [Some("group"), Some("second"), Some("third")]);
    assert!(rows.iter().all(|row| row.group == Some(GROUP)));
    let revisions: Vec<u64> = rows.iter().map(|row| row.step.revision).collect();
    assert!(revisions.windows(2).all(|w| w[0] < w[1]), "{revisions:?}");

    assert!(e.undo().unwrap().is_some());
    assert_eq!(x_of(&e), start, "one undo takes the three back");
    assert_eq!(e.redo_label(), Some("group"));
    assert!(e.redo().unwrap().is_some());
    assert_eq!(x_of(&e), 3.0, "one redo brings them back");
    assert_eq!(e.applied_rows_since(0).len(), 3, "a row per command");
}

/// The person's step under a full history is not pushed out by joins.
#[test]
fn joins_never_push_the_persons_older_step_out() {
    let mut e = BoardEngine::new(board(), 10);
    e.set_undo_depth(2);
    let start = x_of(&e);
    e.execute(move_to(0.5)).unwrap(); // the person's
    grouped(&mut e, 1.0);
    for n in 0..150 {
        assert_eq!(join(&mut e, 2.0 + f64::from(n), "route"), Ok(1));
    }
    assert_eq!(e.undo_len(), 2);
    assert_eq!(e.undo_depth(), 2, "the depth is back");
    assert!(e.undo().unwrap().is_some(), "the group");
    assert_eq!(x_of(&e), 0.5);
    assert!(e.undo().unwrap().is_some(), "the person's step");
    assert_eq!(x_of(&e), start);
}

/// A save between two joined commands: neither the folded board nor the
/// board under the group reads saved.
#[test]
fn a_save_between_two_joined_commands_is_forgotten() {
    let mut e = BoardEngine::new(board(), 10);
    grouped(&mut e, 1.0);
    e.mark_saved();
    assert!(e.is_at_save_point());
    assert_eq!(join(&mut e, 2.0, "second"), Ok(1));
    assert!(!e.is_at_save_point(), "the board changed since the save");
    e.undo().unwrap();
    assert!(!e.is_at_save_point(), "nor is the board under the group");

    // A save under the group stays exact.
    let mut e = BoardEngine::new(board(), 10);
    grouped(&mut e, 1.0);
    assert_eq!(join(&mut e, 2.0, "second"), Ok(1));
    e.undo().unwrap();
    assert!(e.is_at_save_point(), "the loaded state");
}

#[test]
fn a_fold_with_no_group_under_or_a_redo_changes_nothing() {
    let mut e = BoardEngine::new(board(), 10);
    grouped(&mut e, 1.0);
    let mark = step_mark();
    e.execute(move_to(2.0)).unwrap();
    assert_eq!(
        e.fold_steps_into_group(mark, UndoGroupId::new(8)),
        Err(FoldRefusal::GroupNotUnder)
    );
    assert_eq!(e.undo_len(), 2, "nothing folded");
    assert_eq!(
        e.fold_steps_into_group(step_mark(), GROUP),
        Ok(0),
        "nothing recorded since"
    );

    // A step to redo above the command's: the fold would cut it.
    e.execute(move_to(3.0)).unwrap();
    e.undo().unwrap();
    assert_eq!(
        e.fold_steps_into_group(mark, GROUP),
        Err(FoldRefusal::RedoPending)
    );
    assert_eq!((e.undo_len(), e.can_redo()), (2, true), "nothing folded");
}

/// The check says what the fold would do, and changes nothing.
#[test]
fn the_fold_check_answers_as_the_fold_and_changes_nothing() {
    let mut e = BoardEngine::new(board(), 10);
    grouped(&mut e, 1.0);
    let mark = step_mark();
    e.execute(move_to(2.0)).unwrap();
    let other = UndoGroupId::new(8);
    assert_eq!(
        e.check_fold_into_group(mark, other),
        Err(FoldRefusal::GroupNotUnder)
    );
    assert_eq!(e.check_fold_into_group(mark, GROUP), Ok(1));
    assert_eq!(e.check_fold_into_group(step_mark(), GROUP), Ok(0));
    assert_eq!(e.undo_len(), 2, "the check folded nothing");
    assert_eq!(e.fold_steps_into_group(mark, GROUP), Ok(1));
    assert_eq!(e.undo_len(), 1);
}

/// #4146's steps of one group: the depth took one, so it is trimmed.
#[test]
fn a_group_that_lost_a_step_to_the_depth_is_trimmed() {
    let mut e = BoardEngine::new(board(), 10);
    e.set_undo_depth(3);
    let mark = step_mark();
    e.execute(move_to(1.0)).unwrap();
    e.execute(move_to(2.0)).unwrap();
    assert_eq!(e.group_steps_after(mark, GROUP), 2);
    e.execute(move_to(3.0)).unwrap();
    assert!(!e.is_group_trimmed(GROUP));
    e.execute(move_to(4.0)).unwrap();
    assert!(e.is_group_trimmed(GROUP), "its first step went");
    e.execute(move_to(5.0)).unwrap();
    assert!(
        !e.is_group_trimmed(GROUP),
        "gone whole, it is no group to move"
    );
}

/// A revision between two folded commands names no state the board keeps.
#[test]
fn a_revision_inside_a_fold_cannot_be_restored() {
    let mut e = BoardEngine::new(board(), 10);
    grouped(&mut e, 1.0);
    let between = e.revision();
    assert_eq!(join(&mut e, 2.0, "second"), Ok(1));
    assert_eq!(
        e.board_at_revision(between),
        Err(BoardAtRevisionError::Folded)
    );
    assert_eq!(e.board_at_revision(e.revision()), Ok(None));
    let before = e.board_at_revision(10).unwrap().expect("the loaded board");
    assert_eq!(before.footprints, board().footprints, "under the group");
}
