//! #4166: a command client's board commands join one undo group through
//! `join_group`. The join is checked before anything runs; the joined
//! steps are one step for the person's Undo and Redo and for `revert`; a
//! refused join or a joined run that did not land leaves the board, its
//! dirty state and both history stacks as they were.

use std::path::Path;

use serde_json::json;
use signex_engine::UndoGroupId;

use super::agent_edit_revert_board_tests::{
    app_with_board, lock_track, outline, refusal, request, revert, track_locked,
};
use super::request::with_join_answer;
use super::{AgentGatePassed, RefusalCause, RequestOutcome, RequestSurface};
use crate::app::Signex;
use crate::app::agent::Origin;

/// `id` with `operands` as the command client of process `pid` sends it.
fn as_client_of(pid: u32, app: &mut Signex, id: &str, operands: &[String]) -> RequestOutcome {
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    let request = request(id, operands);
    app.with_origin(Origin::agent(Some(pid)), |app| {
        let subject = app.agent_subject();
        app.run_command_request(surface, subject, request).0
    })
}

/// `id` on `board` with `more` operands, joining `group`, as the client
/// every fixture command runs as (process 42).
pub(super) fn joined(
    app: &mut Signex,
    id: &str,
    board: &Path,
    group: u64,
    more: &[&str],
) -> RequestOutcome {
    let mut operands = vec![
        format!("document={}", board.display()),
        format!("join_group={group}"),
    ];
    operands.extend(more.iter().map(|operand| operand.to_string()));
    as_client_of(42, app, id, &operands)
}

/// Everything a refused join must leave as it was: the board, its dirty
/// mark, both stacks with their labels and groups, and the client steps.
pub(crate) fn held_state(app: &Signex, board: &Path) -> String {
    let docs = &app.document_state;
    let engine = docs.board_engine(board).expect("the board");
    let mut labels: Vec<(u64, String)> = (docs.agent_edits.labels.iter())
        .map(|(group, label)| (group.get(), label.clone()))
        .collect();
    labels.sort();
    format!(
        "{:?}|dirty {}|undo {} {:?} {:?}|redo {} {:?} {:?}|{labels:?}",
        engine.board(),
        docs.is_document_dirty(board),
        engine.undo_len(),
        engine.undo_label(),
        engine.next_undo_group(),
        engine.can_redo(),
        engine.redo_label(),
        engine.next_redo_group(),
    )
}

pub(super) fn code(app: &Signex) -> Option<&'static str> {
    app.document_state.refusal_code()
}

/// Three different board commands joined into one group are one step for
/// the person's Undo and Redo and for `revert`. Fails on the base code:
/// `join_group` is no operand of these commands there, so the request does
/// not parse.
#[test]
fn three_board_commands_joined_are_one_step_for_undo_redo_and_revert() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let snapshot = |app: &Signex| format!("{:?}", app.document_state.pcb_board(&board));
    let before = snapshot(&app);
    let dirty_before = app.document_state.is_document_dirty(&board);

    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    let n = group.get();
    let outlined = joined(
        &mut app,
        "set_board_outline",
        &board,
        n,
        &["start=0,-5", "end=20,5"],
    );
    assert_eq!(outlined.undo_group(), Some(group), "{outlined:?}");
    let ids = format!("ids={}", super::agent_edit_revert_board_tests::TRACK);
    let unlocked = joined(&mut app, "unlock_board_items", &board, n, &[&ids]);
    assert_eq!(unlocked.undo_group(), Some(group), "{unlocked:?}");
    let (_, _, data) = unlocked.into_channel_verdict();
    assert_eq!(data.expect("an answer")["group"], json!(n));
    let after = snapshot(&app);
    assert_ne!(after, before);
    let engine = app.document_state.board_engine(&board).unwrap();
    // #4166: the joined commands fold into the group's step.
    assert_eq!(engine.undo_len(), 1, "one step of the undo depth");
    assert_eq!(engine.undo_group_top_len(group), 1, "one step, one group");
    assert_eq!(engine.undo_group_len(group), 1);
    let record = &app.document_state.undo_groups[&group];
    assert_eq!(record.boards, vec![board.clone()]);
    let edits = &app.document_state.agent_edits;
    assert_eq!(
        edits.labels.get(&group).map(String::as_str),
        Some("Command client: lock_board_items on board.snxpcb"),
        "the group keeps its first command's label"
    );

    assert!(app.step_board_history(&board, true), "the person's Undo");
    assert_eq!(snapshot(&app), before, "one Undo takes all three back");
    assert_eq!(app.document_state.is_document_dirty(&board), dirty_before);
    assert!(app.step_board_history(&board, false), "the person's Redo");
    assert_eq!(snapshot(&app), after, "one Redo brings all three back");

    let answer = match revert(&mut app, &board, n, &[]) {
        RequestOutcome::Answered { data, .. } => data,
        other => panic!("not reverted: {other:?}"),
    };
    assert_eq!(answer["reverted"], true, "{answer}");
    assert_eq!(snapshot(&app), before, "one revert takes all three back");
    let engine = app.document_state.board_engine(&board).unwrap();
    assert!(!engine.can_undo() && !engine.can_redo(), "nothing is left");
    assert_eq!(app.document_state.is_document_dirty(&board), dirty_before);
}

/// The board has a step the person undid: the join is refused before the
/// command runs, and the board, its dirty mark and both stacks (the redo
/// entry included) are exactly as before; the person's Redo still works.
/// Fails on the base code: the operand does not parse there.
#[test]
fn a_join_over_a_redo_entry_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    app.execute_board_commands(&board, vec![outline(10.0)], None)
        .expect("the person's edit runs");
    assert!(app.step_board_history(&board, true), "and is undone");
    let before = held_state(&app, &board);

    let outcome = joined(
        &mut app,
        "set_board_outline",
        &board,
        group.get(),
        &["start=0,0", "end=30,30"],
    );
    let why = refusal(outcome);
    assert!(why.contains("can redo"), "{why}");
    assert!(why.ends_with("nothing was changed"), "{why}");
    assert_eq!(code(&app), Some("join_would_drop_redo"));
    assert_eq!(held_state(&app, &board), before, "nothing changed");
    assert!(app.step_board_history(&board, false), "the redo is kept");
}

/// A joined command that recorded a board step and then did not land (a
/// refusal part-way) takes that step back: the board, its dirty mark and
/// both stacks are as before, and the group is the newest step again; a
/// redo entry the person has on another board is kept and still redoes.
/// Fails on the base code: a refused run leaves its plain step on top.
#[test]
fn a_joined_run_refused_part_way_leaves_the_group_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    // A redo entry on another open board: the rollback leaves it alone.
    let other = dir.path().join("other.snxpcb");
    let blank: signex_types::pcb::PcbBoard =
        serde_json::from_value(json!({"uuid": uuid::Uuid::from_u128(9)})).unwrap();
    app.open_pcb_tab(other.clone(), "other.snxpcb".into(), blank);
    app.execute_board_commands(&other, vec![outline(10.0)], None)
        .expect("the person's edit on the other board");
    assert!(app.step_board_history(&other, true), "and is undone");
    let before = held_state(&app, &board);
    let other_before = held_state(&app, &other);

    let watch = app.watch_run().joining(Some(group));
    // What the run did before it was refused: one board step.
    app.execute_board_commands(&board, vec![outline(10.0)], None)
        .expect("the run's first step");
    let refused = RequestOutcome::refused("refused part-way", RefusalCause::NotAvailable);
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    let outcome = app.with_landed_group(refused, watch, surface);

    assert!(
        matches!(outcome, RequestOutcome::Refused { .. }),
        "{outcome:?}"
    );
    assert_eq!(held_state(&app, &board), before, "as before the run");
    assert_eq!(held_state(&app, &other), other_before, "redo entry kept");
    let engine = app.document_state.board_engine(&board).unwrap();
    assert_eq!(engine.next_undo_group(), Some(group));
    assert!(track_locked(&app, &board), "the group's own step stays");
    assert!(app.step_board_history(&other, false), "the person's Redo");
}

/// The person's edit, or another client's, between two commands makes the
/// next join a refusal with its reason, and nothing changes.
#[test]
fn a_later_step_by_the_person_or_another_client_refuses_the_join() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    let n = group.get();
    let corners = ["start=0,0", "end=30,30"];

    // Another client's join of this client's group.
    let operands = [
        format!("document={}", board.display()),
        format!("join_group={n}"),
        "start=0,0".to_string(),
        "end=30,30".to_string(),
    ];
    let before = held_state(&app, &board);
    let why = refusal(as_client_of(43, &mut app, "set_board_outline", &operands));
    assert!(why.contains("another command client"), "{why}");
    assert_eq!(code(&app), Some("join_other_client"));
    assert_eq!(held_state(&app, &board), before);

    // Another client's step on top.
    let ids = format!("ids={}", super::agent_edit_revert_board_tests::TRACK);
    let other = [format!("document={}", board.display()), ids];
    let theirs = as_client_of(43, &mut app, "unlock_board_items", &other);
    assert!(theirs.undo_group().is_some(), "{theirs:?}");
    let before = held_state(&app, &board);
    let why = refusal(joined(&mut app, "set_board_outline", &board, n, &corners));
    assert!(why.contains("not the newest step"), "{why}");
    assert_eq!(code(&app), Some("join_not_newest"));
    assert_eq!(held_state(&app, &board), before);

    // The person's edit on top.
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let n = lock_track(&mut app, &board)
        .undo_group()
        .expect("a group")
        .get();
    app.execute_board_commands(&board, vec![outline(10.0)], None)
        .expect("the person's edit runs");
    let before = held_state(&app, &board);
    let why = refusal(joined(&mut app, "set_board_outline", &board, n, &corners));
    assert!(why.contains("not the newest step"), "{why}");
    assert_eq!(code(&app), Some("join_not_newest"));
    assert_eq!(held_state(&app, &board), before);
}

/// An unknown group, a group the person undid and a group on another board
/// are refused, each with its reason; so is a join outside the command
/// channel.
#[test]
fn an_unknown_undone_or_foreign_group_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let corners = ["start=0,0", "end=30,30"];

    let why = refusal(joined(&mut app, "set_board_outline", &board, 999, &corners));
    assert!(why.contains("not a step a command client made"), "{why}");
    assert_eq!(code(&app), Some("join_unknown_group"));

    // A step of this client on another board.
    let other = dir.path().join("other.snxpcb");
    let blank: signex_types::pcb::PcbBoard =
        serde_json::from_value(json!({"uuid": uuid::Uuid::from_u128(9)})).unwrap();
    app.open_pcb_tab(other.clone(), "other.snxpcb".into(), blank);
    let elsewhere = app.mint_undo_group();
    let step = crate::app::CheckedStep {
        label: "Command client: set_board_outline on other.snxpcb",
        expected_revision: app.document_state.board_engine(&other).unwrap().revision(),
    };
    app.execute_board_commands_grouped(&other, vec![outline(10.0)], step, elsewhere)
        .expect("the other board's step runs");
    let record = crate::app::UndoGroupSheets {
        kind: crate::app::UndoGroupKind::Command,
        boards: vec![other.clone()],
        ..Default::default()
    };
    app.document_state.record_undo_group(elsewhere, record);
    let label = "Command client: set_board_outline on other.snxpcb".to_string();
    app.record_client_step(elsewhere, label, &Origin::agent(Some(42)));
    let before = held_state(&app, &board);
    let why = refusal(joined(
        &mut app,
        "set_board_outline",
        &board,
        elsewhere.get(),
        &corners,
    ));
    assert!(why.contains("another document"), "{why}");
    assert_eq!(code(&app), Some("join_other_document"));
    assert_eq!(held_state(&app, &board), before);

    // A group the person undid.
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    assert!(app.step_board_history(&board, true), "the person's Undo");
    let before = held_state(&app, &board);
    let why = refusal(joined(
        &mut app,
        "set_board_outline",
        &board,
        group.get(),
        &corners,
    ));
    assert!(why.contains("was undone"), "{why}");
    assert_eq!(code(&app), Some("join_group_undone"));
    assert_eq!(held_state(&app, &board), before);

    // The window has no client step to join.
    assert!(app.step_board_history(&board, false), "the person's Redo");
    let operands = [
        format!("document={}", board.display()),
        format!("join_group={}", group.get()),
        "start=0,0".to_string(),
        "end=30,30".to_string(),
    ];
    let subject = app.window_subject();
    let gui = RequestSurface::Gui { window: None };
    let request = request("set_board_outline", &operands);
    let (outcome, _) = app.run_command_request(gui, subject, request);
    let why = refusal(outcome);
    assert!(why.contains("command channel"), "{why}");
    assert_eq!(code(&app), Some("join_needs_client"));
}

/// A lease on the board refuses the join with the lease's reason.
#[test]
fn a_join_on_a_leased_board_is_refused() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let (host, book) = holder_host();
    app.install_extensions(host);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    hold(&book, &board);
    let before = held_state(&app, &board);

    let corners = ["start=0,0", "end=30,30"];
    let why = refusal(joined(
        &mut app,
        "set_board_outline",
        &board,
        group.get(),
        &corners,
    ));
    assert!(why.contains(HELD_REASON), "{why}");
    assert_eq!(held_state(&app, &board), before);
}

/// A dry run's answer whose join would be accepted names the group; a
/// real answer and an answer without a join are left as they are.
#[test]
fn a_dry_runs_answer_names_the_group_it_would_join() {
    let group = Some(UndoGroupId::new(7));
    let dry = RequestOutcome::answered(json!({"dry_run": true}));
    let named = with_join_answer(dry.clone(), group);
    assert_eq!(
        named,
        RequestOutcome::answered(json!({"dry_run": true, "join_group": 7}))
    );
    let real = RequestOutcome::answered(json!({"dry_run": false}));
    assert_eq!(with_join_answer(real.clone(), group), real);
    assert_eq!(with_join_answer(dry.clone(), None), dry);
}
