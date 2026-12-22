//! #4114: a person-origin operand run of a dragging move or a route (no
//! window surface reaches one today; this guards the path) lands at once.
//! Its Command Log row reads
//! "waiting for its DRC check" until the check lands, and is then settled
//! with its result line; no outcome is kept for a headless run nobody runs.
//! Replay refuses such a row: neither command is on its safe list.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::super::operands_of;
use super::fixtures::*;
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::panels::command_log::LogOutcome;

const R1: Uuid = Uuid::from_u128(7);

fn track(id: u128, a: (f64, f64), b: (f64, f64), net: u32) -> Value {
    json!({
        "uuid": Uuid::from_u128(id), "start": {"x": a.0, "y": a.1},
        "end": {"x": b.0, "y": b.1}, "width": 0.25, "layer": "TopCopper", "net": net
    })
}

/// R1 at (10, 10) with its net A pad at (11, 10) and net A's track from
/// (20, 10) onto it, and pads P1 at (0, 30) and P2 at (10, 30) of net A;
/// open in its tab.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    app_with(dir, board_value())
}

/// `board` open in its tab.
fn app_with(dir: &Path, board: Value) -> (Signex, PathBuf) {
    let board: PcbBoard = serde_json::from_value(board).expect("a board");
    let mut app =
        crate::app::handlers::menu::export::tests::app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

/// The board of [`app_with_board`].
fn board_value() -> Value {
    let pad = |id: u128, reference: &str, x: f64, y: f64, at: f64| {
        json!({
            "uuid": Uuid::from_u128(id), "reference": reference,
            "position": {"x": x, "y": y}, "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(id * 16), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": at, "y": 0.0}, "size": {"x": 1.0, "y": 0.5},
                "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
            }]
        })
    };
    json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}],
        "footprints": [
            pad(7, "R1", 10.0, 10.0, 1.0),
            pad(8, "P1", 0.0, 30.0, 0.0),
            pad(9, "P2", 10.0, 30.0, 0.0)
        ],
        "segments": [track(900, (20.0, 10.0), (11.0, 10.0), 1)]
    })
}

/// `id` with `operands`, run as the person's logged command: its row's
/// number once the task it left ran, the check owed by then landed.
fn run_logged_and_landed(app: &mut Signex, id: &str, operands: &[String]) -> u64 {
    let command = AppCommandId::new(id).expect("an id");
    let texts: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let (outcome, task) = app.logged_command(&command, operands_of(&args), None, |app| {
        app.run_operands(&command, &args)
    });
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("the answer waits for its check: {outcome:?}");
    };
    assert!(app.owes_copper_check(ticket), "a check is owed");
    let row = newest(app);
    assert_eq!(
        row.outcome,
        LogOutcome::Warn("waiting for its DRC check".to_string())
    );
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the check lands");
    assert!(!app.owes_copper_check(ticket), "the check landed");
    row.seq
}

#[test]
fn a_persons_dragging_move_settles_its_row_once_its_check_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(10.0, 12.0));
    let operands = [
        format!("document={}", path.display()),
        format!("id={R1}"),
        format!("at={},{}", at.x, at.y),
    ];
    let seq = run_logged_and_landed(&mut app, "set_footprint_position", &operands);

    let row = app
        .ui_state
        .command_log
        .log
        .row(seq)
        .expect("the row")
        .clone();
    assert_eq!(row.outcome, LogOutcome::Ok(None));
    let line = row.result_line.expect("a result line");
    assert!(line.contains("designator=R1"), "{line}");
    assert!(app.document_state.agent_edits.finished.is_empty());
    assert_eq!(app.document_state.agent_edits.in_flight, 0);
}

#[test]
fn a_persons_route_row_settles_and_its_replay_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let operands = [
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
    ];
    let seq = run_logged_and_landed(&mut app, "place_board_quick_route", &operands);

    let row = app
        .ui_state
        .command_log
        .log
        .row(seq)
        .expect("the row")
        .clone();
    assert_eq!(row.outcome, LogOutcome::Ok(None));
    assert!(app.document_state.agent_edits.finished.is_empty());
    replay(&mut app, seq);
    assert_not_replayable(&app);
}

/// #4141: the person's route whose check missed a failed pour settles its
/// row as a warning, not as a clean run.
#[test]
fn a_persons_route_with_an_incomplete_check_settles_its_row_as_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let board = crate::app::command::failed_pour_fixture::with_failed_pour(board_value(), false);
    let (mut app, path) = app_with(dir.path(), board);
    let operands = [
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
    ];
    let seq = run_logged_and_landed(&mut app, "place_board_quick_route", &operands);

    let row = app.ui_state.command_log.log.row(seq).expect("the row");
    let incomplete = LogOutcome::Warn("its DRC check is incomplete".to_string());
    assert_eq!(row.outcome, incomplete);
}

/// The Messages lines this test's thread logged in `lines` that say a
/// check is incomplete. Read from a `Capture`, not the shared ring, so a
/// test running beside it on another thread adds none (#4130).
fn incomplete_lines(lines: &[crate::diagnostics::DiagnosticEntry]) -> usize {
    (lines.iter())
        .filter(|entry| entry.message.contains("is incomplete"))
        .count()
}

fn route_operands(path: &Path) -> [String; 3] {
    [
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
    ]
}

/// #4141: the person's route whose check missed a failed pour says so in
/// the Messages panel once.
#[test]
fn a_persons_incomplete_route_says_so_once_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let board = crate::app::command::failed_pour_fixture::with_failed_pour(board_value(), false);
    let (mut app, path) = app_with(dir.path(), board);
    let capture = crate::diagnostics::Capture::begin();
    run_logged_and_landed(&mut app, "place_board_quick_route", &route_operands(&path));

    assert_eq!(incomplete_lines(&capture.finish()), 1);
}

/// #4141: a person's route answered at once because its check could not
/// start (no worker, nothing deferred) settles its row as a warning, not
/// Ok; an answer without coverage stays Ok.
#[test]
fn a_persons_route_whose_check_failed_at_once_settles_its_row_as_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let command = AppCommandId::new("place_board_quick_route").expect("an id");
    let operands = route_operands(&path);
    let texts: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let failed = json!({"drc": null, "drc_coverage": {
        "status": "failed", "passes": [],
        "reasons": [{"pass": null, "code": "rules_not_compiled", "message": "a rule is wrong"}]
    }});
    let clean = json!({"drc": []});
    for (answer, expected) in [
        (
            failed,
            LogOutcome::Warn("its DRC check did not run: a rule is wrong".to_string()),
        ),
        (clean, LogOutcome::Ok(None)),
    ] {
        let _ = app.logged_command(&command, operands_of(&args), None, |_| {
            (CommandOutcome::Answered(answer), iced::Task::none())
        });
        assert_eq!(newest(&app).outcome, expected);
    }
}

/// #4141: the same route undone before its check lands says nothing in
/// the Messages panel about coverage, and its row is not a warning.
#[test]
fn a_persons_stale_incomplete_route_says_nothing_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let board = crate::app::command::failed_pour_fixture::with_failed_pour(board_value(), false);
    let (mut app, path) = app_with(dir.path(), board);
    let capture = crate::diagnostics::Capture::begin();
    let command = AppCommandId::new("place_board_quick_route").expect("an id");
    let operands = route_operands(&path);
    let texts: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let (outcome, task) = app.logged_command(&command, operands_of(&args), None, |app| {
        app.run_operands(&command, &args)
    });
    assert!(
        matches!(outcome, CommandOutcome::Deferred { .. }),
        "{outcome:?}"
    );
    let seq = newest(&app).seq;
    let undone = app.document_state.undo_board(&path).expect("undoes");
    assert!(undone, "the route is taken back");
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the check lands");

    assert_eq!(incomplete_lines(&capture.finish()), 0);
    let row = app.ui_state.command_log.log.row(seq).expect("the row");
    assert_eq!(row.outcome, LogOutcome::Ok(None));
}
