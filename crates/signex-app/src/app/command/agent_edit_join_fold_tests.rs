//! #4166: a joined command folds into its group's newest board step, so a
//! group costs one step of the undo depth: the person's older steps are
//! never pushed out by joins, a save between two joined commands is not
//! taken for the folded board, each command keeps its own provenance row,
//! and a group the depth trimmed is never half reverted.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;
use signex_engine::Command;
use signex_types::theme::Color;
use uuid::Uuid;

use super::RequestOutcome;
use super::agent_edit_join_group_tests::{code, held_state, joined};
use super::agent_edit_revert_board_tests::{
    TRACK, app_with_board, lock_track, outline, refusal, revert,
};
use crate::app::agent::Origin;
use crate::app::{CheckedStep, Signex};

fn snapshot(app: &Signex, board: &Path) -> String {
    format!("{:?}", app.document_state.pcb_board(board))
}

/// A track of `GND` at `x`, joined to `group`: it lands at once, and its
/// answer waits for its DRC check (or comes at once when no check runs).
fn joined_route(app: &mut Signex, board: &Path, group: u64, x: usize) {
    let (start, end) = (format!("start={x},20"), format!("end={x},25"));
    let more = [start.as_str(), end.as_str(), "net=GND", "layer=TopCopper"];
    let landed = match joined(app, "place_board_track", board, group, &more) {
        RequestOutcome::Waiting { ticket } => app.copper_check_group(ticket),
        other => other.undo_group(),
    };
    let landed = landed.map(|g| g.get());
    assert_eq!(landed, Some(group), "route {x} joined the group");
}

/// The person's edit, then a client's group of a lock and 150 joined
/// routes: the board before, after the person's edit, and the group.
fn person_edit_then_150_routes(app: &mut Signex, board: &Path) -> (String, String, u64) {
    let before = snapshot(app, board);
    app.execute_board_commands(board, vec![outline(10.0)], None)
        .expect("the person's edit");
    let after_person = snapshot(app, board);
    let group = lock_track(app, board).undo_group().expect("a group").get();
    for x in 0..150 {
        joined_route(app, board, group, x);
    }
    (before, after_person, group)
}

/// 150 joined routes past an undo depth of 100: the person's edit stays,
/// one revert takes all of them back, and the person's Undo still takes
/// back their edit. Fails on the code before: each route is a step of its
/// own, and the depth pushes the person's edit out.
#[test]
fn joined_routes_never_push_the_persons_edit_out_and_revert_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let (before, after_person, group) = person_edit_then_150_routes(&mut app, &board);
    let engine = app.document_state.board_engine(&board).unwrap();
    assert_eq!(engine.undo_len(), 2, "the person's edit and the group");

    let answer = match revert(&mut app, &board, group, &[]) {
        RequestOutcome::Answered { data, .. } => data,
        other => panic!("not reverted: {other:?}"),
    };
    assert_eq!(answer["reverted"], true, "{answer}");
    assert_eq!(snapshot(&app, &board), after_person, "all 150 went back");
    assert!(app.step_board_history(&board, true), "the person's Undo");
    assert_eq!(snapshot(&app, &board), before, "their edit went back");
}

/// The same with the person's own Undo and Redo of the group.
#[test]
fn the_persons_undo_and_redo_of_joined_routes_keep_their_edit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let (before, after_person, _) = person_edit_then_150_routes(&mut app, &board);
    let after_all = snapshot(&app, &board);

    assert!(app.step_board_history(&board, true), "Undo of the group");
    assert_eq!(snapshot(&app, &board), after_person);
    assert!(app.step_board_history(&board, false), "Redo of the group");
    assert_eq!(snapshot(&app, &board), after_all);
    assert!(app.step_board_history(&board, true));
    assert!(app.step_board_history(&board, true), "the person's Undo");
    assert_eq!(snapshot(&app, &board), before);
    assert!(!app.step_board_history(&board, true), "nothing older");
}

/// Saved between two joined commands: the folded board is not the saved
/// one, nor is the board under the group. Fails on the code before: the
/// joined step is a step of its own (the depth assert).
#[test]
fn a_save_between_two_joined_commands_is_not_taken_for_the_folded_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    app.document_state.mark_board_saved(&board);
    app.document_state.sync_history_dirty(&board);
    assert!(!app.document_state.is_document_dirty(&board), "saved");

    let corners = ["start=0,-5", "end=20,5"];
    let outlined = joined(&mut app, "set_board_outline", &board, group.get(), &corners);
    assert_eq!(outlined.undo_group(), Some(group), "{outlined:?}");
    let engine = app.document_state.board_engine(&board).unwrap();
    assert_eq!(engine.undo_len(), 1, "folded into the group's step");
    assert!(
        app.document_state.is_document_dirty(&board),
        "changed since"
    );
    assert!(app.step_board_history(&board, true), "Undo of the group");
    assert!(
        app.document_state.is_document_dirty(&board),
        "the board under the group is not the saved one either"
    );
}

/// One row per command in `query_provenance`, each with its own revision,
/// its label and the group; the undo label names the group once. Fails on
/// the code before: the rows name no group.
#[test]
fn each_joined_command_keeps_its_own_provenance_row() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    let step_label = app
        .document_state
        .board_engine(&board)
        .unwrap()
        .undo_label()
        .map(str::to_string);
    let corners = ["start=0,-5", "end=20,5"];
    let n = group.get();
    let _ = joined(&mut app, "set_board_outline", &board, n, &corners);
    let ids = format!("ids={TRACK}");
    let _ = joined(&mut app, "unlock_board_items", &board, n, &[&ids]);
    let engine = app.document_state.board_engine(&board).unwrap();
    assert_eq!(engine.undo_len(), 1);
    assert_eq!(
        engine.undo_label().map(str::to_string),
        step_label,
        "named once"
    );

    let operand = format!("document={}", board.display());
    let answer = super::queries::tests::answer(&mut app, "query_provenance", &[&operand]);
    let rows: Vec<&Value> = (answer["steps"].as_array().expect("steps").iter())
        .filter(|step| step["history"] == "board")
        .collect();
    let commands: Vec<&str> = rows.iter().filter_map(|r| r["command"].as_str()).collect();
    assert_eq!(
        commands,
        [
            "lock_board_items",
            "set_board_outline",
            "unlock_board_items"
        ],
        "{answer}"
    );
    let revisions: Vec<u64> = rows.iter().filter_map(|r| r["revision"].as_u64()).collect();
    assert!(revisions.windows(2).all(|w| w[0] < w[1]), "{answer}");
    assert!(rows.iter().all(|row| row["group"] == n), "{answer}");
    assert_eq!(
        rows[0].get("label").and_then(Value::as_str),
        step_label.as_deref()
    );
}

/// A client's group of three board steps (as a run that made several
/// steps, #4146) on a board that keeps two: it lost its oldest step.
fn trimmed_group(app: &mut Signex, board: &Path) -> signex_engine::UndoGroupId {
    let engine = app.document_state.board_engine_mut(board).unwrap();
    engine.set_undo_depth(2);
    let group = app.mint_undo_group();
    let label = "Command client: set_board_outline on board.snxpcb";
    for size in [10.0, 20.0, 30.0] {
        let step = CheckedStep {
            label,
            expected_revision: app.document_state.board_engine(board).unwrap().revision(),
        };
        app.execute_board_commands_grouped(board, vec![outline(size)], step, group)
            .expect("the group's step");
    }
    let record = crate::app::UndoGroupSheets {
        kind: crate::app::UndoGroupKind::Command,
        boards: vec![board.to_path_buf()],
        ..Default::default()
    };
    app.document_state.record_undo_group(group, record);
    app.record_client_step(group, label.to_string(), &Origin::agent(Some(42)));
    let engine = app.document_state.board_engine(board).unwrap();
    assert!(
        engine.is_group_trimmed(group),
        "the depth took its oldest step"
    );
    group
}

/// `revert` of a group the depth trimmed is refused with `group_trimmed`,
/// and nothing changes. Fails on the code before: it takes back the two
/// steps left, half the group.
#[test]
fn a_revert_of_a_trimmed_group_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = trimmed_group(&mut app, &board);
    let before = held_state(&app, &board);

    let why = refusal(revert(&mut app, &board, group.get(), &[]));
    assert!(why.contains("undo depth"), "{why}");
    assert!(why.ends_with("nothing was changed"), "{why}");
    assert_eq!(code(&app), Some("group_trimmed"));
    assert_eq!(held_state(&app, &board), before, "nothing changed");
}

/// The person's Undo of a trimmed group takes back what is left, and
/// Messages says the older steps could not be undone. Fails on the code
/// before: no line is logged.
#[test]
fn the_persons_undo_of_a_trimmed_group_takes_back_what_is_left_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let needle = "older steps on board.snxpcb were dropped by the undo depth";
    let logged = crate::diagnostics::logged_count(needle);
    let group = trimmed_group(&mut app, &board);
    let after_first = {
        let held = app.document_state.pcb_board(&board).unwrap();
        let mut board = held.clone();
        outline(10.0)
            .apply(&mut board)
            .expect("the first step's outline");
        format!("{:?}", Some(&board))
    };

    assert!(app.step_board_history(&board, true), "the person's Undo");
    let engine = app.document_state.board_engine(&board).unwrap();
    assert!(!engine.can_undo(), "both steps left went back");
    assert!(!engine.has_undo_group(group));
    assert_eq!(
        snapshot(&app, &board),
        after_first,
        "back to the first step"
    );
    assert!(
        crate::diagnostics::logged_count(needle) > logged,
        "Messages says so"
    );
}

/// The net colours the group's step `r` sets: one net in red `r`.
fn colour_step(r: u8) -> HashMap<Uuid, Color> {
    HashMap::from([(Uuid::from_u128(7), Color::new(r, 0, 0, 255))])
}

/// The net colours of `sheet`.
fn colours(app: &Signex, sheet: &Path) -> HashMap<Uuid, Color> {
    app.document_state.engines[sheet]
        .document()
        .net_colors
        .clone()
}

/// Everything a refused revert must leave on `sheet` as it was: its bytes,
/// revision, dirty mark, both stacks with their groups, and the client
/// steps.
fn held_sheet(app: &Signex, sheet: &Path, group: signex_engine::UndoGroupId) -> String {
    let docs = &app.document_state;
    let engine = &docs.engines[sheet];
    let mut labels: Vec<(u64, String)> = (docs.agent_edits.labels.iter())
        .map(|(group, label)| (group.get(), label.clone()))
        .collect();
    labels.sort();
    format!(
        "{}|rev {}|dirty {}|at {}|undo {} {:?} {}|redo {} {:?}|{labels:?}",
        engine.serialize().expect("the sheet encodes"),
        engine.revision(),
        docs.is_document_dirty(sheet),
        engine.undo_position(),
        engine.steps_from_top(true).count(),
        engine.next_undo_group(),
        engine.undo_group_len(group),
        engine.steps_from_top(false).count(),
        engine.next_redo_group(),
    )
}

/// A client's group of three steps on the top sheet (as a run that made
/// several steps, #4146), then an undo depth of two: it lost its oldest.
fn trimmed_sheet_group(app: &mut Signex, sheet: &Path) -> signex_engine::UndoGroupId {
    let group = app.mint_undo_group();
    for r in [10, 20, 30] {
        let colors = colour_step(r);
        let engine = app.document_state.engines.get_mut(sheet).unwrap();
        engine.begin_transaction().unwrap();
        engine.execute(Command::SetNetColors { colors }).unwrap();
        engine.commit_transaction(Some(group)).unwrap();
    }
    let record = crate::app::UndoGroupSheets {
        kind: crate::app::UndoGroupKind::Command,
        live: vec![sheet.to_path_buf()],
        ..Default::default()
    };
    app.document_state.record_undo_group(group, record);
    let label = "Command client: color_net on top.snxsch";
    app.record_client_step(group, label.to_string(), &Origin::agent(Some(42)));
    let engine = app.document_state.engines.get_mut(sheet).unwrap();
    engine.set_undo_depth(2);
    assert!(
        engine.is_group_trimmed(group),
        "the depth took its oldest step"
    );
    group
}

/// The same on a sheet: `revert` of a group the depth trimmed is refused
/// with `group_trimmed` and nothing changes; the person's Undo then takes
/// back the two steps left and Messages says the older one could not go.
/// Fails without the sheet arm of `trimmed_refusal` (the revert takes back
/// half the group) or without the sheet group's warning line.
#[test]
fn a_trimmed_sheet_group_is_refused_by_revert_and_undone_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = super::project_name_tests::project_app(&dir);
    let sheet = dir.path().join("top.snxsch");
    let needle = "older steps on top.snxsch were dropped by the undo depth";
    let logged = crate::diagnostics::logged_count(needle);
    let group = trimmed_sheet_group(&mut app, &sheet);
    let before = held_sheet(&app, &sheet, group);

    let why = refusal(revert(&mut app, &sheet, group.get(), &[]));
    assert!(why.contains("undo depth"), "{why}");
    assert!(why.ends_with("nothing was changed"), "{why}");
    assert_eq!(code(&app), Some("group_trimmed"));
    assert_eq!(held_sheet(&app, &sheet, group), before, "nothing changed");

    let engine = &app.document_state.engines[&sheet];
    assert_eq!(engine.undo_group_len(group), 2, "two steps left");
    assert!(app.apply_engine_undo(false), "the person's Undo");
    let engine = &app.document_state.engines[&sheet];
    assert!(!engine.has_undo_group(group), "both steps left went back");
    assert!(!engine.can_undo(), "nothing older");
    assert_eq!(
        colours(&app, &sheet),
        colour_step(10),
        "the first step stays"
    );
    assert!(
        crate::diagnostics::logged_count(needle) > logged,
        "Messages says so"
    );
}
