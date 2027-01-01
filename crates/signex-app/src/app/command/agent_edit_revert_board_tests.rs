//! #4075: a command client's board edit names its undo group in the reply,
//! is recorded as that client's step, and `revert` takes it back from the
//! board, with every document of the group or none, under the refusals a
//! sheet step has.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_engine::Command;
use signex_engine::pcb::BoardCommand;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::theme::Color;
use uuid::Uuid;

use super::project_name_tests::project_app;
use super::{AgentGatePassed, CommandArgs, CommandRequest, RequestOutcome, RequestSurface};
use crate::app::Signex;
use crate::app::agent::{Origin, Status};
use crate::app::core::undo_groups::{BOARDS_TURN, OtherMembers};
use crate::keymap::AppCommandId;

const TRACK: Uuid = Uuid::from_u128(2);

/// The project app with a board that has one track, in the project that
/// names it (a command client reaches only project documents, #1924), open
/// in its tab.
fn app_with_board(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 3, "name": "GND"}],
        "segments": [{"uuid": TRACK, "start": {"x": 0.0, "y": 0.0},
                      "end": {"x": 10.0, "y": 0.0}, "width": 0.5,
                      "layer": "TopCopper", "net": 3}]
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    (app, path)
}

fn request(id: &str, operands: &[String]) -> CommandRequest {
    let command = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    CommandRequest::new(command, args)
}

/// `id` with `operands` as a command client sends it.
fn as_client(app: &mut Signex, id: &str, operands: &[String]) -> RequestOutcome {
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    let request = request(id, operands);
    app.with_origin(Origin::agent(Some(42)), |app| {
        let subject = app.agent_subject();
        app.run_command_request(surface, subject, request).0
    })
}

fn lock_track(app: &mut Signex, board: &Path) -> RequestOutcome {
    let operands = [
        format!("document={}", board.display()),
        format!("ids={TRACK}"),
    ];
    as_client(app, "lock_board_items", &operands)
}

fn revert(app: &mut Signex, document: &Path, group: u64, more: &[String]) -> RequestOutcome {
    let mut operands = vec![
        format!("document={}", document.display()),
        format!("group={group}"),
    ];
    operands.extend_from_slice(more);
    as_client(app, "revert", &operands)
}

fn refusal(outcome: RequestOutcome) -> String {
    match outcome {
        RequestOutcome::Refused { reason, .. } => reason,
        other => panic!("not refused: {other:?}"),
    }
}

fn track_locked(app: &Signex, board: &Path) -> bool {
    let held = app.document_state.pcb_board(board).expect("the board");
    held.segments.iter().any(|s| s.uuid == TRACK && s.locked)
}

fn outline(size: f64) -> BoardCommand {
    BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: size, y: 0.0 },
            Point { x: size, y: size },
        ],
    }
}

#[test]
fn a_board_command_names_its_group_and_revert_takes_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let dirty_before = app.document_state.is_document_dirty(&board);

    let outcome = lock_track(&mut app, &board);
    let group = outcome.undo_group().expect("the edit names its group");
    let (status, _, data) = outcome.into_channel_verdict();
    assert_eq!(status, Status::Answered);
    assert_eq!(data.expect("an answer")["group"], json!(group.get()));
    assert!(track_locked(&app, &board));
    let edits = &app.document_state.agent_edits;
    assert_eq!(
        edits.labels.get(&group).map(String::as_str),
        Some("Command client: lock_board_items on board.snxpcb"),
        "recorded as the client's step, under the catalog's label"
    );
    // The origin is the one admission read for the request.
    assert_eq!(edits.origins.get(&group), Some(&Origin::agent(Some(42))));

    let answer = match revert(&mut app, &board, group.get(), &[]) {
        RequestOutcome::Answered { data, .. } => data,
        other => panic!("not reverted: {other:?}"),
    };
    assert_eq!(answer["reverted"], true, "{answer}");
    assert!(!track_locked(&app, &board), "the board is as it was");
    let engine = app.document_state.board_engine(&board).unwrap();
    assert!(!engine.can_redo(), "a revert leaves nothing to redo");
    assert_eq!(app.document_state.is_document_dirty(&board), dirty_before);
}

#[test]
fn a_run_that_changes_nothing_names_no_group() {
    let outcome = RequestOutcome::ran();
    assert_eq!(outcome.into_channel_verdict(), (Status::Ran, None, None));
}

#[test]
fn a_step_not_made_by_a_client_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let operands = [
        format!("document={}", board.display()),
        format!("ids={TRACK}"),
    ];
    // A headless run as the CLI makes it: `dispatch_command_headless` needs
    // a process booted headless, which `Signex::new` is not, so the test
    // runs past that check and reads the group as the request path does.
    let CommandRequest { command, args, .. } = request("lock_board_items", &operands);
    let watch = app.watch_run();
    let (ran, _) = app.run_headless_command_in_test(&command, args);
    let outcome = RequestOutcome::of(app.commands.catalog(), command.as_str(), ran);
    let outcome = app.with_landed_group(outcome, watch, RequestSurface::Headless);
    let group = outcome
        .undo_group()
        .expect("a headless run lands in a group");

    let why = refusal(revert(&mut app, &board, group.get(), &[]));
    assert!(why.contains("not a step a command client made"), "{why}");
    assert!(track_locked(&app, &board), "nothing changed");
}

/// A person's step from a menu, a key or the canvas (the window surface) is
/// never recorded as a client's, so `revert` cannot take it: a plain one has
/// no group to name, and a grouped one is refused.
#[test]
fn a_persons_step_from_the_window_is_never_a_clients() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let operands = [
        format!("document={}", board.display()),
        format!("ids={TRACK}"),
    ];
    // The window's lock acts on the person's selection on the board in view
    // (`PcbMsg::LockRequested`), as the menu row and key do.
    app.select_pcb_items(&[pcb_geom::ItemRef::Track(TRACK)]);
    let subject = app.window_subject();
    let request = request("lock_board_items", &operands);
    let gui = RequestSurface::Gui { window: None };
    let (outcome, _) = app.run_command_request(gui, subject, request);
    assert!(track_locked(&app, &board), "the person's step ran");
    let labels = &app.document_state.agent_edits.labels;
    assert!(labels.is_empty(), "no client step is recorded");
    let engine = app.document_state.board_engine(&board).expect("engine");
    assert_eq!(
        (outcome.undo_group(), engine.next_undo_group()),
        (None, None),
        "the window keeps its step plain: no group for a client to name"
    );

    // A person's grouped board step, as Compare Board with Schematic's
    // Apply makes one.
    let group = app.mint_undo_group();
    let step = crate::app::CheckedStep {
        label: "Compare Board with Schematic",
        expected_revision: app.document_state.board_engine(&board).unwrap().revision(),
    };
    app.execute_board_commands_grouped(&board, vec![outline(10.0)], step, group)
        .expect("the person's grouped step runs");
    let record = crate::app::UndoGroupSheets {
        kind: crate::app::UndoGroupKind::CompareBoard,
        others: OtherMembers::of(BOARDS_TURN, vec![board.clone()]),
        ..Default::default()
    };
    app.document_state.record_undo_group(group, record);
    let held = |app: &Signex| format!("{:?}", app.document_state.pcb_board(&board));
    let board_before = held(&app);

    let why = refusal(revert(&mut app, &board, group.get(), &[]));
    assert!(why.contains("not a step a command client made"), "{why}");
    assert_eq!(held(&app), board_before, "nothing changed");
    assert!(app.document_state.undo_groups.contains_key(&group));
    let labels = &app.document_state.agent_edits.labels;
    assert!(labels.is_empty(), "still no client step");
}

/// A lease on the board refuses the revert of a client's board step: nothing
/// moves, and the step stays the client's.
#[test]
fn a_revert_on_a_leased_board_is_refused_and_changes_nothing() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let (host, book) = holder_host();
    app.install_extensions(host);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    let dirty = app.document_state.is_document_dirty(&board);
    hold(&book, &board);

    let why = refusal(revert(&mut app, &board, group.get(), &[]));
    assert!(why.contains(HELD_REASON), "{why}");
    assert!(track_locked(&app, &board), "nothing changed");
    assert_eq!(app.document_state.is_document_dirty(&board), dirty);
    let labels = &app.document_state.agent_edits.labels;
    assert!(labels.contains_key(&group), "still the client's step");
}

/// A one-step sheet command run outside an `apply_edits` list is recorded as
/// the client's step by `run_as_one_step`, under its own label (the file
/// name), which the request path keeps; `revert` takes it back and the
/// unsaved mark is as it was. The board tests above cover the request path's
/// own record (`record_client_step`).
#[test]
fn a_sheet_command_outside_an_edit_list_names_its_group_and_reverts() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = dir.path().join("top.snxsch");
    let colours = |app: &Signex| {
        app.document_state.engines[&top]
            .document()
            .net_colors
            .clone()
    };
    let before = colours(&app);
    let dirty_before = app.document_state.is_document_dirty(&top);
    let operands = [
        format!("document={}", top.display()),
        "at=2,0".to_string(),
        "color=#336699".to_string(),
    ];

    let color_net = AppCommandId::new("color_net").expect("a catalog id");
    assert!(super::agent_edits::runs_as_one_step(
        &app.commands,
        &color_net
    ));
    let outcome = as_client(&mut app, "color_net", &operands);
    let group = outcome.undo_group().expect("the colour lands in a group");
    let (_, _, data) = outcome.into_channel_verdict();
    assert_eq!(data.expect("an answer")["group"], json!(group.get()));
    assert_ne!(colours(&app), before, "the net is painted");
    let edits = &app.document_state.agent_edits;
    assert_eq!(
        edits.labels.get(&group).map(String::as_str),
        Some("Command client: color_net on top.snxsch"),
        "recorded by run_as_one_step, not relabelled by the request path"
    );
    assert_eq!(edits.origins.get(&group), Some(&Origin::agent(Some(42))));

    let answer = match revert(&mut app, &top, group.get(), &[]) {
        RequestOutcome::Answered { data, .. } => data,
        other => panic!("not reverted: {other:?}"),
    };
    assert_eq!(answer["reverted"], true, "{answer}");
    assert_eq!(colours(&app), before, "the sheet is as it was");
    assert!(!app.document_state.engines[&top].can_redo());
    assert_eq!(app.document_state.is_document_dirty(&top), dirty_before);
}

#[test]
fn a_board_step_under_a_later_step_or_with_a_redo_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    app.execute_board_commands(&board, vec![outline(10.0)], None)
        .expect("the person's edit runs");

    let why = refusal(revert(&mut app, &board, group.get(), &[]));
    assert!(why.contains("not the newest step"), "{why}");

    assert!(
        app.step_board_history(&board, true),
        "the person undoes theirs"
    );
    let why = refusal(revert(&mut app, &board, group.get(), &[]));
    assert!(why.contains("can redo"), "{why}");
    assert!(track_locked(&app, &board), "nothing changed");

    let older = [String::from("allow_older=true")];
    app.execute_board_commands(&board, vec![outline(20.0)], None)
        .expect("a later edit");
    let why = refusal(revert(&mut app, &board, group.get(), &older));
    assert!(why.contains("sheets only"), "{why}");
}

/// The three forms of `revert` a board does not take, each word for word.
#[test]
fn a_form_only_sheets_take_is_refused_on_a_board_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let group = lock_track(&mut app, &board).undo_group().expect("a group");
    let other = app.mint_undo_group();
    let label = "Agent: test".to_string();
    app.record_client_step(other, label, &Origin::agent(Some(42)));
    app.execute_board_commands(&board, vec![outline(10.0)], None)
        .expect("a later edit");

    let one = group.get().to_string();
    let both = format!("[{one},{}]", other.get());
    let older = "allow_older=true";
    let newest = "is a board: revert the board's step while it is the newest";
    for (group, form, want) in [
        (
            &one,
            older,
            format!(
                "`allow_older=true` takes back steps on sheets only, and board.snxpcb {newest}"
            ),
        ),
        (
            &one,
            "edits=[0]",
            format!("`edits` takes back steps on sheets only, and board.snxpcb {newest}"),
        ),
        (
            &both,
            older,
            "a list of groups takes back steps on sheets only, and board.snxpcb is a board: \
             revert each board step while it is the newest"
                .to_string(),
        ),
    ] {
        let operands = [
            format!("document={}", board.display()),
            format!("group={group}"),
            form.to_string(),
        ];
        let why = refusal(as_client(&mut app, "revert", &operands));
        let want = format!("{want}; nothing was changed");
        assert!(why.contains(&want), "{form}: {why}");
    }
    assert!(track_locked(&app, &board), "nothing changed");
}

/// A step on a board and a sheet together: the call names both or the
/// revert is refused, counting what it left out; named, both go back.
#[test]
fn a_board_and_sheet_step_goes_back_on_every_document_named() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(&dir);
    let top = dir.path().join("top.snxsch");
    let colours_before = app.document_state.engines[&top]
        .document()
        .net_colors
        .clone();

    let group = app.mint_undo_group();
    let mut colours = std::collections::HashMap::new();
    colours.insert(Uuid::from_u128(0x77), Color::new(6, 0, 0, 255));
    let engine = app.document_state.engines.get_mut(&top).unwrap();
    engine.begin_transaction().unwrap();
    engine
        .execute(Command::SetNetColors { colors: colours })
        .unwrap();
    engine.commit_transaction(Some(group)).unwrap();
    let lock = BoardCommand::SetItemsLocked {
        items: vec![(signex_engine::pcb::BoardItemId::Segment(TRACK), true)],
    };
    let step = crate::app::CheckedStep {
        label: "Agent: test",
        expected_revision: app.document_state.board_engine(&board).unwrap().revision(),
    };
    app.execute_board_commands_grouped(&board, vec![lock], step, group)
        .expect("the board step runs");
    let record = crate::app::UndoGroupSheets {
        kind: crate::app::UndoGroupKind::Command,
        live: vec![top.clone()],
        others: OtherMembers::of(BOARDS_TURN, vec![board.clone()]),
        ..Default::default()
    };
    app.document_state.record_undo_group(group, record);
    let label = "Agent: test".to_string();
    app.record_client_step(group, label, &Origin::agent(Some(42)));

    let why = refusal(revert(&mut app, &board, group.get(), &[]));
    assert!(why.contains("1 not named"), "{why}");
    assert!(
        !why.contains("top.snxsch"),
        "a refusal never names it: {why}"
    );
    assert!(track_locked(&app, &board), "nothing changed");

    let documents = [format!("documents={}", json!([top.display().to_string()]))];
    let answer = match revert(&mut app, &board, group.get(), &documents) {
        RequestOutcome::Answered { data, .. } => data,
        other => panic!("not reverted: {other:?}"),
    };
    assert_eq!(
        answer["sheets"].as_array().map(Vec::len),
        Some(2),
        "{answer}"
    );
    assert!(!track_locked(&app, &board), "the board went back");
    let colours = &app.document_state.engines[&top].document().net_colors;
    assert_eq!(*colours, colours_before, "and the sheet with it");
    assert!(!app.document_state.undo_groups.contains_key(&group));
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn a_revert_answers_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 5] = [
        a_form_only_sheets_take_is_refused_on_a_board_by_name,
        a_board_command_names_its_group_and_revert_takes_it_back,
        a_sheet_command_outside_an_edit_list_names_its_group_and_reverts,
        a_board_step_under_a_later_step_or_with_a_redo_is_refused,
        a_board_and_sheet_step_goes_back_on_every_document_named,
    ];
    for check in checks {
        crate::app::state::document_kinds::in_reverse_order(check);
    }
}
