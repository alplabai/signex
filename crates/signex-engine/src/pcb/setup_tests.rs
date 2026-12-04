//! #3479: the board's pour clearance as one undoable edit.

use signex_types::pcb::{PcbBoard, PcbSetup};
use uuid::Uuid;

use super::{BoardCommand, BoardCommandError, BoardEngine};

fn board(setup: bool) -> PcbBoard {
    let mut board: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::nil() })).unwrap();
    board.setup = setup.then_some(PcbSetup {
        grid_size: 1.27,
        trace_width: 0.25,
        via_diameter: 0.6,
        via_drill: 0.3,
        clearance: 0.2,
        track_min_width: 0.1,
        via_min_diameter: 0.4,
        via_min_drill: 0.2,
        pour_clearance: None,
    });
    board
}

fn with_pour(engine: &BoardEngine, mm: Option<f64>) -> BoardCommand {
    let mut setup = engine.board().setup.clone().unwrap_or(PcbSetup {
        grid_size: 0.0,
        trace_width: 0.0,
        via_diameter: 0.0,
        via_drill: 0.0,
        clearance: 0.0,
        track_min_width: 0.0,
        via_min_diameter: 0.0,
        via_min_drill: 0.0,
        pour_clearance: None,
    });
    setup.pour_clearance = mm;
    BoardCommand::SetBoardSetup {
        setup: Some(Box::new(setup)),
    }
}

fn pour(engine: &BoardEngine) -> Option<f64> {
    engine.board().setup.as_ref().and_then(|s| s.pour_clearance)
}

#[test]
fn a_pour_clearance_is_one_undo_step() {
    let mut engine = BoardEngine::new(board(true), 1);
    let command = with_pour(&engine, Some(0.4));
    engine.execute(command).expect("a positive value is set");
    assert_eq!(pour(&engine), Some(0.4));
    engine.undo().expect("undo runs");
    assert_eq!(pour(&engine), None);
    engine.redo().expect("redo runs");
    assert_eq!(pour(&engine), Some(0.4));
    assert_eq!(engine.board().setup.as_ref().unwrap().clearance, 0.2);
}

#[test]
fn a_board_without_a_setup_takes_one_and_undo_gives_none() {
    let mut engine = BoardEngine::new(board(false), 1);
    let command = with_pour(&engine, Some(0.4));
    engine.execute(command).expect("set");
    assert_eq!(pour(&engine), Some(0.4));
    engine.undo().expect("undo runs");
    assert!(engine.board().setup.is_none());
    engine.redo().expect("redo runs");
    assert_eq!(pour(&engine), Some(0.4), "redo keeps the value");
}

#[test]
fn a_bad_pour_clearance_is_refused() {
    let mut engine = BoardEngine::new(board(true), 1);
    for bad in [0.0, -0.1] {
        let command = with_pour(&engine, Some(bad));
        assert_eq!(
            engine.execute(command),
            Err(BoardCommandError::NotPositive {
                field: "pour_clearance"
            })
        );
    }
    let command = with_pour(&engine, Some(f64::NAN));
    assert!(engine.execute(command).is_err());
    assert_eq!(pour(&engine), None);
}
