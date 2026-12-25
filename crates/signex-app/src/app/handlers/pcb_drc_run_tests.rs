//! The readers of a board's last DRC run agree (#3032): see `pcb_drc_run.rs`.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

fn board() -> PcbBoard {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.27},
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 50.0, "y": 0.0},
            {"x": 50.0, "y": 40.0}, {"x": 0.0, "y": 40.0}
        ],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "nets": [],
        "footprints": []
    }))
    .expect("the fixture board")
}

fn query(app: &mut Signex, id: &str, path: &std::path::Path) -> Value {
    let command = AppCommandId::new(id).unwrap();
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

/// `check_drc` of the board at `path`, driven to its answer.
fn check_drc(app: &mut Signex, path: &std::path::Path) -> Value {
    let command = AppCommandId::new("check_drc").unwrap();
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
    let outcome = match app.run_query(&command, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn panel_stale(app: &Signex, path: &std::path::Path) -> bool {
    let pcb = app.document_state.pcb_board(path).expect("board");
    let panel = app.pcb_drc_panel_for(path, pcb);
    assert!(panel.ran);
    panel.stale
}

/// After a run, and after an edit that DRC reads, the plan, the status
/// answer, the panel and the accessor say the same.
#[test]
fn the_readers_agree_after_a_run_and_after_an_invalidating_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path: PathBuf = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());

    assert!(app.drc_run_for(&path).is_none());
    let task = app.update(Message::Menu(MenuMessage::command("run_drc")));
    settle(&mut app, task);

    let run = app.drc_run_for(&path).expect("the run landed");
    assert!(!run.stale);
    assert_eq!(run.edits_since, 0);
    assert!(!panel_stale(&app, &path));
    let plan = query(&mut app, "layout_plan_status", &path);
    assert_eq!(plan["drc_current"], true, "{plan}");
    let status = query(&mut app, "board_status", &path);
    assert_eq!(status["drc"]["ran"], true, "{status}");
    assert_eq!(status["drc"]["stale"], false, "{status}");
    assert_eq!(status["drc"]["edits_since"], 0, "{status}");

    // Any board edit bumps the revision, which is all the accessor reads.
    let (revision, mut options) = {
        let engine = app.document_state.board_engine(&path).unwrap();
        (engine.revision(), engine.board().options.clone())
    };
    options.layout_plan.placement.keep.push("R1".into());
    let step = CheckedStep {
        label: "edit",
        expected_revision: revision,
    };
    let command = BoardCommand::SetBoardOptions {
        options: Box::new(options),
    };
    app.execute_board_commands(&path, vec![command], Some(step))
        .expect("the edit applies");

    let run = app.drc_run_for(&path).expect("still the last run");
    assert!(run.stale);
    assert_eq!(run.edits_since, 1);
    assert!(panel_stale(&app, &path));
    let plan = query(&mut app, "layout_plan_status", &path);
    assert_eq!(plan["drc_current"], false, "{plan}");
    let status = query(&mut app, "board_status", &path);
    assert_eq!(status["drc"]["stale"], true, "{status}");
    assert_eq!(status["drc"]["edits_since"], 1, "{status}");
}

/// #4093: a clean `check_drc` is the board's last DRC run, as Run DRC is:
/// `board_status`, the plan's checks stage and the panel read it, and it
/// changes no document, no dirty flag and no undo step. An edit after it
/// makes it stale.
#[test]
fn a_check_drc_is_the_last_run_the_readers_agree_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path: PathBuf = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());

    let status = query(&mut app, "board_status", &path);
    assert_eq!(status["drc"]["ran"], false, "{status}");
    assert_eq!(status["drc"]["finished_at"], Value::Null, "{status}");
    let (revision, undo) = {
        let engine = app.document_state.board_engine(&path).unwrap();
        (engine.revision(), engine.undo_len())
    };

    let checked = check_drc(&mut app, &path);
    assert_eq!(checked["findings"], json!([]), "{checked}");
    let engine = app.document_state.board_engine(&path).unwrap();
    assert_eq!(engine.revision(), revision, "no document change");
    assert_eq!(engine.undo_len(), undo, "no undo step");
    assert!(!app.document_state.is_document_dirty(&path));
    let status = query(&mut app, "board_status", &path);
    let drc = &status["drc"];
    assert_eq!(drc["ran"], true, "{status}");
    assert_eq!(drc["violations"], 0, "{status}");
    assert_eq!(drc["waived"], 0, "{status}");
    assert_eq!(drc["edits_since"], 0, "{status}");
    assert_eq!(drc["stale"], false, "{status}");
    assert!(drc["finished_at"].is_string(), "{status}");
    let plan = query(&mut app, "layout_plan_status", &path);
    assert_eq!(plan["drc_current"], true, "{plan}");
    assert_eq!(plan["stages"][3]["stage"], "checks", "{plan}");
    assert_eq!(plan["stages"][3]["state"], "done", "{plan}");
    assert!(!panel_stale(&app, &path));

    let mut options = app.document_state.pcb_board(&path).unwrap().options.clone();
    options.layout_plan.placement.keep.push("R1".into());
    let step = CheckedStep {
        label: "edit",
        expected_revision: revision,
    };
    let command = BoardCommand::SetBoardOptions {
        options: Box::new(options),
    };
    app.execute_board_commands(&path, vec![command], Some(step))
        .expect("the edit applies");
    let status = query(&mut app, "board_status", &path);
    assert_eq!(status["drc"]["stale"], true, "{status}");
    assert_eq!(status["drc"]["edits_since"], 1, "{status}");
    let plan = query(&mut app, "layout_plan_status", &path);
    assert_eq!(plan["stages"][3]["state"], "not_started", "{plan}");
}

/// `run_drc` with the operands given, driven to its end.
fn run_drc(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new("run_drc").unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let (outcome, task) = app.run_operands(&command, &args);
    settle(app, task);
    outcome
}

/// #4123: `run_drc document=<B>` runs on board B while board A is in view
/// and keeps the result for B; with no `document` it runs on the board in
/// view; a board that is not open is refused as the other board commands
/// refuse it.
#[test]
fn run_drc_runs_on_the_board_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("a.snxpcb".into());
    let a: PathBuf = dir.path().join("a.snxpcb");
    let b: PathBuf = dir.path().join("b.snxpcb");
    app.open_pcb_tab(a.clone(), "a".into(), board());
    app.open_pcb_tab_behind(b.clone(), "b".into(), board());
    assert_eq!(app.active_tab_path().as_deref(), Some(a.as_path()));

    let named = format!("document={}", b.display());
    let outcome = run_drc(&mut app, &[&named]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(app.drc_run_for(&b).is_some(), "B's run is kept");
    assert!(app.drc_run_for(&a).is_none(), "A was not run");
    assert_eq!(app.active_tab_path().as_deref(), Some(a.as_path()));
    let status = query(&mut app, "board_status", &b);
    assert_eq!(status["drc"]["ran"], true, "{status}");

    let outcome = run_drc(&mut app, &[]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(app.drc_run_for(&a).is_some(), "the board in view ran");

    let closed = dir.path().join("c.snxpcb");
    app.document_state.projects[0].data.pcb_file = Some("c.snxpcb".into());
    let named = format!("document={}", closed.display());
    match run_drc(&mut app, &[&named]) {
        CommandOutcome::Disabled { reason } => {
            let reason = signex_i18n::RenderTranslatable::render_en_us(&reason);
            // `named_board`'s wording, not `run_drc_on`'s own guard.
            assert!(
                reason.contains(" is referenced by a project but not open; open it first"),
                "{reason}"
            );
        }
        other => panic!("not refused: {other:?}"),
    }
    assert!(app.drc_run_for(&a).is_some(), "the last run is kept");
}
