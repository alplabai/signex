//! #4166: a joined run whose fold a board refuses
//! (`join_not_folded`) goes back whole. Board content, dirty mark and both
//! stacks are as before; the revision moved forward and the reason names
//! it, so an edit sent with the board read again runs. With two boards,
//! every board is checked before any folds.
//!
//! Test-only seam: the join checks (`join_not_newest`,
//! `join_would_drop_redo`, `join_other_document`) keep every command from
//! reaching a refused fold, so these tests lay the run's step on the board
//! themselves, after its mark, and hand the run to `landed_joined`, the
//! function the request path calls once a joined command landed.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_engine::UndoGroupId;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::join_group::JoinRollBack;
use super::joined_run::{landed_joined, with_stuck_boards};
use crate::app::agent::Origin;
use crate::app::command::agent_edit_join_group_tests::{code, held_state};
use crate::app::command::agent_edit_revert_board_tests::{
    app_with_board, lock_track, outline, refusal, request,
};
use crate::app::command::{AgentGatePassed, RefusalCause, RequestOutcome, RequestSurface};
use crate::app::{CheckedStep, Signex};

/// A step of `group` on `board` setting an outline of `size`, as a client's
/// step records it.
fn grouped_step(app: &mut Signex, board: &Path, group: UndoGroupId, size: f64) {
    let step = CheckedStep {
        label: "Command client: set_board_outline",
        expected_revision: app.document_state.board_engine(board).unwrap().revision(),
    };
    app.execute_board_commands_grouped(board, vec![outline(size)], step, group)
        .expect("the grouped step");
}

/// The joined run's own step on `board`, recorded after its mark.
fn run_step(app: &mut Signex, board: &Path, size: f64) {
    app.execute_board_commands(board, vec![outline(size)], None)
        .expect("the run's step");
}

/// `set_board_outline` on `board` as the command client of process 42,
/// checked against `if_revision`.
fn outline_at(app: &mut Signex, board: &Path, if_revision: u64) -> RequestOutcome {
    let operands = [
        format!("document={}", board.display()),
        "start=0,-5".to_string(),
        "end=20,5".to_string(),
    ];
    let mut request = request("set_board_outline", &operands);
    request.if_revision = Some(if_revision);
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    app.with_origin(Origin::agent(Some(42)), |app| {
        let subject = app.agent_subject();
        app.run_command_request(surface, subject, request).0
    })
}

/// A refused fold leaves board content, dirty mark and both stacks as they
/// were, moves the revision forward and names it; the stale revision is
/// refused and the one read again runs. Fails if the refusal gave the old
/// revision back, kept the run's step, or named no revision.
#[test]
fn a_refused_fold_keeps_the_board_and_moves_the_revision_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    // Another group's step on top: the run's step cannot fold into `group`.
    let other = app.mint_undo_group();
    grouped_step(&mut app, &board, other, 20.0);
    let before = held_state(&app, &board);
    let revision_before = app.board_revision(&board);

    let mark = signex_engine::step_mark();
    run_step(&mut app, &board, 30.0);
    let why = refusal(landed_joined(&mut app, RequestOutcome::ran(), mark, group));

    assert_eq!(code(&app), Some("join_not_folded"));
    assert_eq!(held_state(&app, &board), before, "content, dirty, stacks");
    let revision_now = app.board_revision(&board);
    assert!(revision_now > revision_before, "the revision moved on");
    let named = format!("board.snxpcb is at revision {revision_now}");
    assert!(why.contains(&named), "{why}");
    assert!(why.contains("read the board again"), "{why}");

    let document = format!("document={}", board.display());
    let read = crate::app::command::queries::tests::answer(&mut app, "read_document", &[&document]);
    assert_eq!(read["revision"], json!(revision_now), "{read}");
    match outline_at(&mut app, &board, revision_before) {
        RequestOutcome::Refused { cause, .. } => assert_eq!(cause, RefusalCause::Revision),
        other => panic!("the stale revision ran: {other:?}"),
    }
    let ran = outline_at(&mut app, &board, revision_now);
    assert!(ran.undo_group().is_some(), "read again, it runs: {ran:?}");
    assert_ne!(held_state(&app, &board), before);
}

/// A second, empty board, open in its tab.
fn second_board(app: &mut Signex, dir: &tempfile::TempDir) -> PathBuf {
    let path = dir.path().join("second.snxpcb");
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(9),
        "nets": [],
        "segments": []
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "second.snxpcb".into(), board);
    path
}

/// A run that left steps on two boards holding the group, where the second
/// (in path order) cannot fold: none folds and the whole run goes back on
/// both. Fails without the check of every board before any fold: the first
/// board folds the run's step into the group and keeps it.
#[test]
fn a_fold_one_board_refuses_folds_none_and_the_whole_run_goes_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let second = second_board(&mut app, &dir);
    let group = app.mint_undo_group();
    grouped_step(&mut app, &board, group, 10.0);
    grouped_step(&mut app, &second, group, 10.0);
    let other = app.mint_undo_group();
    grouped_step(&mut app, &second, other, 20.0);
    let before = (held_state(&app, &board), held_state(&app, &second));
    let revisions = (app.board_revision(&board), app.board_revision(&second));

    let mark = signex_engine::step_mark();
    run_step(&mut app, &board, 30.0);
    run_step(&mut app, &second, 40.0);
    let why = refusal(landed_joined(&mut app, RequestOutcome::ran(), mark, group));

    assert_eq!(code(&app), Some("join_not_folded"));
    let after = (held_state(&app, &board), held_state(&app, &second));
    assert_eq!(after.0, before.0, "the first board folded nothing");
    assert_eq!(after.1, before.1, "the second board as before");
    assert!(app.board_revision(&board) > revisions.0, "{why}");
    assert!(app.board_revision(&second) > revisions.1, "{why}");
    assert!(why.contains("board.snxpcb is at revision"), "{why}");
    assert!(why.contains("second.snxpcb is at revision"), "{why}");
}

/// A joined run that did not land, where one board cannot take its step
/// back (#4166, the failed take-back no earlier test reached; #4170): the
/// refusal ends with the clause naming that board alone, the stuck board
/// stays marked unsaved at the engine's revision, and the other board is
/// taken back to how it was. The take-back failure is planted with the
/// engine's test seam (`BoardEngine::fail_next_rollback`). Fails if the
/// stuck board is not named, a taken-back board is named, the stuck board
/// reads saved or keeps an old revision, or the other board keeps the step.
#[test]
fn a_board_that_cannot_take_its_step_back_is_named_and_stays_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let second = second_board(&mut app, &dir);
    let group = app.mint_undo_group();
    let before = held_state(&app, &board);

    let mark = signex_engine::step_mark();
    run_step(&mut app, &board, 30.0);
    run_step(&mut app, &second, 40.0);
    (app.document_state.board_engine_mut(&second).unwrap()).fail_next_rollback();
    let refused = RequestOutcome::refused("r", RefusalCause::NotAvailable);
    let why = refusal(landed_joined(&mut app, refused, mark, group));

    assert_eq!(
        why,
        "r; the board may still hold the command's change on second.snxpcb; read the board again"
    );
    assert_eq!(
        held_state(&app, &board),
        before,
        "the first board went back"
    );
    assert!(
        app.document_state.is_document_dirty(&second),
        "the stuck board reads unsaved"
    );
    let engine = app.document_state.board_engine(&second).unwrap();
    assert!(!engine.is_at_save_point());
    assert_eq!(app.board_revision(&second), engine.revision());
}

/// A board whose steps could not be taken back ends the reason with the
/// clause naming it by file name; with none stuck the reason is as given.
/// Fails if the clause is dropped, reworded or not put last.
#[test]
fn a_stuck_board_ends_the_reason_and_none_leaves_it_as_it_was() {
    let stuck = JoinRollBack {
        taken_back: Vec::new(),
        stuck: vec![PathBuf::from("/x/board.snxpcb")],
    };
    assert_eq!(
        with_stuck_boards("r".into(), &stuck),
        "r; the board may still hold the command's change on board.snxpcb; read the board again"
    );
    let none = JoinRollBack {
        taken_back: vec![PathBuf::from("/x/board.snxpcb")],
        stuck: Vec::new(),
    };
    assert_eq!(with_stuck_boards("r".into(), &none), "r");
}
