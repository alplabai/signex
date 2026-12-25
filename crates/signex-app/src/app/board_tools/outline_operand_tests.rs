//! #4092 — `set_board_outline` from operands: a rectangle or typed corners
//! become the board outline in one undo step; a bad outline is refused and
//! changes nothing; the board reads, DRC and the layout plan follow the new
//! outline.

use std::path::Path;

use serde_json::{Value, json};
use signex_drc::{DrcRules, ViolationKind};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::Point;
use signex_types::pcb_sketch::BoardSketch;
use signex_types::sketch::baked_kinds::BakedKind;

use super::copper_tests::{app_with, app_with_board, board, board_of, live, run_operands, undo};
use crate::app::command::{CommandArgs, CommandOutcome, OperandError};
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state
        .board_engine(path)
        .expect("board")
        .revision()
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("board")
        .undo_len()
}

fn redo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Redo));
}

/// `operands` set as the outline, the answer taken.
fn outline(app: &mut Signex, path: &Path, operands: &[&str]) -> Value {
    match run_operands(app, path, "set_board_outline", operands) {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("{operands:?}: {other:?}"),
    }
}

/// The answer of the query `id` on the board at `path`.
fn query(app: &mut Signex, path: &Path, id: &str) -> Value {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("{id}: {other:?}"),
    }
}

/// The parts the design rule check finds outside the board outline.
fn parts_outside(app: &Signex, path: &Path) -> usize {
    let board = board_of(app, path);
    let rules = DrcRules::for_board(board, &[]).expect("rules");
    signex_drc::run(board, &rules).count(ViolationKind::PartOutsideBoard)
}

/// The rectangle `start` and `end` name is stored as four corners, Y up in
/// the answer as typed; one undo puts back the board with no outline.
#[test]
fn a_rectangle_becomes_the_outline_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    let outcome = run_operands(
        &mut app,
        &path,
        "set_board_outline",
        &["start=0,0", "end=30,20"],
    );
    let CommandOutcome::Answered(answer) = &outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        answer["outline"],
        json!([[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [0.0, 20.0]])
    );
    assert_eq!(answer["corners"], 4);
    assert_eq!(answer["size_mm"], json!([30.0, 20.0]));
    assert_eq!(answer["replaced"], false);
    assert_eq!(answer["revision"], revision(&app, &path));
    // The model's y grows down: the board origin mirrors Y.
    assert_eq!(
        board_of(&app, &path).outline,
        [
            Point::new(0.0, 0.0),
            Point::new(30.0, 0.0),
            Point::new(30.0, -20.0),
            Point::new(0.0, -20.0),
        ]
    );
    let set = live(&app, &path);
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "one undo step");
    redo(&mut app);
    assert_eq!(live(&app, &path), set, "one redo step sets it again");
}

/// Five typed corners are stored in the order given, and replace an
/// outline already there.
#[test]
fn typed_corners_replace_the_outline_in_their_order() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run_operands(
        &mut app,
        &path,
        "set_board_outline",
        &["start=0,0", "end=10,10"],
    );
    let corners = "corners=0,0;30,0;30,20;15,30;0,20";
    let outcome = run_operands(&mut app, &path, "set_board_outline", &[corners]);
    let CommandOutcome::Answered(answer) = &outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        answer["outline"],
        json!([
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 20.0],
            [15.0, 30.0],
            [0.0, 20.0]
        ])
    );
    assert_eq!(answer["replaced"], true);
    assert_eq!(answer["size_mm"], json!([30.0, 30.0]));
}

/// Each refusal says why and leaves the board and its revision as they
/// were.
#[test]
fn a_bad_outline_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    let held = revision(&app, &path);
    let undo_steps = undo_len(&app, &path);
    // 1e13 mm is 1e19 nm, past the i64 nm the board file stores (~9.2e12 mm).
    let cases: [(&[&str], &str); 11] = [
        (&["corners=0,0;1,0"], "takes three or more corners"),
        (&["corners=0,0;inf,0;1,1"], "not a finite number: inf,0"),
        (&["corners=0,0;infmm,0;1,1"], "not a finite number: infmm,0"),
        (
            &["corners=0,0;1e13,0;1e13,1e13"],
            "A point lies outside what the board file can store",
        ),
        (&["corners=0,0;10,0;10,5;0,0"], "repeats the corner 0,0"),
        (
            &["corners=0,0;10,10;10,0;0,10"],
            "crosses itself near 5,5 mm",
        ),
        (&["corners=0,0;10,0;20,0"], "encloses no area"),
        (&["start=0,0", "end=10,0"], "encloses no area"),
        (&["start=0,0", "end=5,5", "corners=0,0;1,0;1,1"], "not both"),
        (&["start=0,0"], "`start` and `end` come together"),
        (&[], "needs `corners`, or `start` and `end`"),
    ];
    for (operands, why) in cases {
        let outcome = run_operands(&mut app, &path, "set_board_outline", operands);
        let CommandOutcome::Disabled { reason } = &outcome else {
            panic!("{operands:?}: {outcome:?}");
        };
        let reason = reason.render_en_us();
        assert!(reason.contains(why), "{operands:?}: {reason}");
        assert_eq!(live(&app, &path), before, "{operands:?}");
        assert_eq!(revision(&app, &path), held, "{operands:?}");
        assert_eq!(undo_len(&app, &path), undo_steps, "{operands:?}");
    }
}

/// A board whose sketch owns the outline refuses the command through the
/// app, naming Board Sketch; the board, its revision and its undo list
/// stay as they were.
#[test]
fn a_sketch_owned_outline_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = board();
    let mut sketch = BoardSketch::default();
    sketch.sketch.record_baked(BakedKind::BoardOutline, true);
    board.sketch = Some(sketch);
    let (mut app, path) = app_with(dir.path(), board);
    let before = live(&app, &path);
    let held = revision(&app, &path);
    let undo_steps = undo_len(&app, &path);
    let outcome = run_operands(
        &mut app,
        &path,
        "set_board_outline",
        &["start=0,0", "end=30,20"],
    );
    let CommandOutcome::Disabled { reason } = &outcome else {
        panic!("{outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(
        reason.contains("the board sketch owns the board outline"),
        "{reason}"
    );
    assert_eq!(live(&app, &path), before);
    assert_eq!(revision(&app, &path), held);
    assert_eq!(undo_len(&app, &path), undo_steps);
}

/// `read_document` answers the corners set, Y up as typed; `board_status`,
/// the design rule check and the layout plan's placement stage read the
/// outline, and follow it when it is replaced. U50 and U60 sit at (60, 0)
/// and (70, 0): off a 30 x 20 board, on a -10..80 x -10..10 one.
#[test]
fn the_board_reads_and_checks_follow_the_new_outline() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    app.ui_state.first_run_tour_open = false;
    let corner = |x: f64, y: f64| json!({"x": x, "y": y});

    outline(&mut app, &path, &["start=0,0", "end=30,20"]);
    let read = query(&mut app, &path, "read_document");
    assert_eq!(
        read["header"]["outline"],
        json!([
            corner(0.0, 0.0),
            corner(30.0, 0.0),
            corner(30.0, 20.0),
            corner(0.0, 20.0)
        ]),
        "{read}"
    );
    let status = query(&mut app, &path, "board_status");
    assert_eq!(status["parts"]["off_board"]["count"], 2, "{status}");
    assert_eq!(parts_outside(&app, &path), 2);
    let plan = query(&mut app, &path, "layout_plan_status");
    let placement = &plan["stages"][0];
    assert_eq!(placement["stage"], "placement", "{plan}");
    assert_eq!(placement["placed"], 0, "{plan}");
    assert_eq!(
        placement["reasons"],
        json!([
            "U50 is not inside the board outline",
            "U60 is not inside the board outline"
        ]),
        "{plan}"
    );

    outline(&mut app, &path, &["corners=-10,-10;80,-10;80,10;-10,10"]);
    let read = query(&mut app, &path, "read_document");
    assert_eq!(
        read["header"]["outline"],
        json!([
            corner(-10.0, -10.0),
            corner(80.0, -10.0),
            corner(80.0, 10.0),
            corner(-10.0, 10.0)
        ]),
        "{read}"
    );
    let status = query(&mut app, &path, "board_status");
    assert_eq!(status["parts"]["off_board"]["count"], 0, "{status}");
    assert_eq!(parts_outside(&app, &path), 0);
    let plan = query(&mut app, &path, "layout_plan_status");
    let placement = &plan["stages"][0];
    assert_eq!(placement["state"], "done", "{plan}");
    assert_eq!(placement["placed"], 2, "{plan}");
}

/// #4069 (docs/DECISIONS.md, 2026-12-21): a board outline keeps its
/// straight corners; the command takes no corner radius.
#[test]
fn the_outline_takes_no_corner_radius() {
    let id = AppCommandId::new("set_board_outline").expect("a catalog id");
    assert_eq!(
        CommandArgs::parse_operands(&id, &["corner_radius=2"]).err(),
        Some(OperandError::Unknown {
            command: "set_board_outline".into(),
            operand: "corner_radius".into(),
        })
    );
}
