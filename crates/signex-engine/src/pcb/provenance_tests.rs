//! #3067 on the board: a step keeps who made it and what it touched through
//! undo and redo, and a new step drops the undone ones.

use std::sync::Arc;

use signex_types::pcb::Point;

use super::super::tests::{FP_A, SEG_2, board, id};
use super::super::{BoardCommand, BoardEngine, BoardItemId};
use crate::provenance::{ObjectRef, StepOrigin, StepProvenance, step_mark};

fn by(command: &str, origin: StepOrigin) -> Arc<StepProvenance> {
    Arc::new(StepProvenance {
        command: command.to_string(),
        operands: Vec::new(),
        origin,
        client: None,
        rule: "ceiling-holds",
    })
}

/// Run `command` as a request from `by` would: mark, run, stamp.
fn run(engine: &mut BoardEngine, command: BoardCommand, by: &Arc<StepProvenance>) {
    let mark = step_mark();
    engine.execute(command).unwrap();
    assert_eq!(engine.stamp_steps_after(mark, by), 1);
}

fn move_a(x: f64) -> BoardCommand {
    BoardCommand::MoveFootprint {
        footprint: id(FP_A),
        to: Point { x, y: 0.0 },
    }
}

fn commands(engine: &BoardEngine, since: u64) -> Vec<Option<String>> {
    engine
        .applied_steps_since(since)
        .into_iter()
        .map(|step| step.provenance.map(|p| p.command.clone()))
        .collect()
}

#[test]
fn a_board_step_lists_its_command_and_objects_through_undo_and_redo() {
    let mut engine = BoardEngine::new(board(), 10);
    run(&mut engine, move_a(5.0), &by("move", StepOrigin::Window));
    let after_move = engine.revision();
    let delete = BoardCommand::DeleteItems {
        items: vec![BoardItemId::Segment(id(SEG_2))],
    };
    run(&mut engine, delete, &by("apply_edits", StepOrigin::Socket));

    let steps = engine.applied_steps_since(0);
    assert_eq!(steps.len(), 2);
    assert_eq!(
        steps[0].changes.changed,
        [ObjectRef::new("footprint", id(FP_A).to_string())]
    );
    assert_eq!(
        steps[1].changes.removed,
        [ObjectRef::new("track", id(SEG_2).to_string())]
    );
    assert_eq!(
        steps[1].provenance.as_ref().unwrap().origin,
        StepOrigin::Socket
    );
    assert_eq!(commands(&engine, after_move), [Some("apply_edits".into())]);

    engine.undo().unwrap();
    assert_eq!(
        commands(&engine, 0),
        [Some("move".into())],
        "undone: not listed"
    );
    engine.redo().unwrap();
    assert_eq!(
        commands(&engine, after_move),
        [Some("apply_edits".into())],
        "redone: listed again, at its redo"
    );
    assert!(engine.applied_steps_since(0)[1].revision > after_move);
}

/// A board with nothing applied (new, or every step undone) lists nothing.
#[test]
fn a_board_with_nothing_applied_lists_no_step() {
    let mut engine = BoardEngine::new(board(), 10);
    assert!(engine.applied_steps_since(0).is_empty(), "a new board");
    run(&mut engine, move_a(5.0), &by("move", StepOrigin::Window));
    engine.undo().unwrap();
    assert!(engine.applied_steps_since(0).is_empty(), "all undone");
}

#[test]
fn a_new_step_after_an_undo_drops_the_undone_one_and_a_gesture_has_no_command() {
    let mut engine = BoardEngine::new(board(), 10);
    run(&mut engine, move_a(5.0), &by("move", StepOrigin::Cli));
    engine.undo().unwrap();
    engine.execute(move_a(7.0)).unwrap();
    assert_eq!(
        commands(&engine, 0),
        [None],
        "the gesture, the undone step gone"
    );
    let mark = step_mark();
    assert_eq!(
        engine.stamp_steps_after(mark, &by("late", StepOrigin::Cli)),
        0
    );
}
