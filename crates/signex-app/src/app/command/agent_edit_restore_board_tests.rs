//! #3915: `restore_revisions` puts a board back to a revision as one undo
//! step that one Undo reverses, and never over unsaved work without
//! `allow_dirty`.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_engine::pcb::BoardCommand;
use signex_i18n::RenderTranslatable;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::project_name_tests::project_app;
use super::{CommandArgs, CommandOutcome};
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

const U1: Uuid = Uuid::from_u128(0x10);

/// U1 at (10, 10) with one SMD pad on its origin.
fn board() -> PcbBoard {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "footprints": [{
            "uuid": U1, "reference": "U1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [{"uuid": Uuid::from_u128(0x11), "number": "1", "pad_type": "smd",
                      "shape": "rect", "position": {"x": 0.0, "y": 0.0},
                      "size": {"x": 1.0, "y": 1.0}, "drill": null,
                      "layers": ["TopCopper"]}]
        }]
    }))
    .unwrap()
}

/// The project app with the board open in front.
fn app_with_board(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board());
    (app, path)
}

fn held_board(app: &Signex, path: &Path) -> PcbBoard {
    app.document_state.pcb_board(path).expect("board").clone()
}

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state
        .board_engine(path)
        .expect("engine")
        .revision()
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("engine")
        .undo_len()
}

fn u1_x(app: &Signex, path: &Path) -> f64 {
    let board = app.document_state.pcb_board(path).expect("board");
    board.footprints[0].position.x
}

/// The person moves U1 to `x`: one board undo step.
fn move_u1(app: &mut Signex, path: &Path, x: f64) {
    let to = Point { x, y: 10.0 };
    let command = BoardCommand::MoveFootprint { footprint: U1, to };
    app.execute_board_commands(path, vec![command], None)
        .expect("the move runs");
}

fn restore(app: &mut Signex, path: &Path, revision: u64, allow_dirty: bool) -> CommandOutcome {
    let document = path.display().to_string();
    let mut operands = vec![
        format!("document={document}"),
        format!("revisions={}", json!({ (document.clone()): revision })),
    ];
    if allow_dirty {
        operands.push("allow_dirty=true".to_string());
    }
    let command = AppCommandId::new("restore_revisions").expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

#[test]
fn a_board_restore_is_one_undo_step_that_one_undo_reverses() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    let before = revision(&app, &path);
    let opened = held_board(&app, &path);
    move_u1(&mut app, &path, 20.0);
    move_u1(&mut app, &path, 30.0);
    let moved = held_board(&app, &path);
    let steps = undo_len(&app, &path);

    let CommandOutcome::Answered(answer) = restore(&mut app, &path, before, true) else {
        panic!("the restore is answered");
    };
    assert_eq!(answer["restored"], true, "{answer}");
    assert_eq!(u1_x(&app, &path), 10.0, "back to the revision");
    assert_eq!(held_board(&app, &path), opened, "the whole board, id kept");
    assert_eq!(undo_len(&app, &path), steps + 1, "one step");
    let now = revision(&app, &path);
    assert_eq!(answer["revisions"][path.display().to_string()], json!(now));
    // The views key on the revision map: it follows the board.
    assert_eq!(app.document_state.pcb_revisions.get(&path), Some(&now));
    let engine = app.document_state.board_engine(&path).expect("engine");
    assert_eq!(
        engine.undo_label(),
        Some("Agent: restore_revisions on board.snxpcb")
    );

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        held_board(&app, &path),
        moved,
        "one undo brings the moves back"
    );
    assert_eq!(undo_len(&app, &path), steps);
}

#[test]
fn a_dirty_board_is_never_restored_without_allow_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    let before = revision(&app, &path);
    move_u1(&mut app, &path, 20.0);
    assert!(app.document_state.is_document_dirty(&path));
    let held = revision(&app, &path);

    let reason = match restore(&mut app, &path, before, false) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };
    assert!(reason.contains("unsaved changes"), "{reason}");
    assert!(reason.contains("allow_dirty"), "{reason}");
    assert_eq!(u1_x(&app, &path), 20.0, "nothing changed");
    assert_eq!(revision(&app, &path), held);

    let outcome = restore(&mut app, &path, before, true);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(u1_x(&app, &path), 10.0, "allow_dirty puts it back");
}

#[test]
fn a_board_already_at_the_revision_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    move_u1(&mut app, &path, 20.0);
    let now = revision(&app, &path);
    let steps = undo_len(&app, &path);
    let CommandOutcome::Answered(answer) = restore(&mut app, &path, now, true) else {
        panic!("the restore is answered");
    };
    assert_eq!(answer["restored"], false, "{answer}");
    assert_eq!(undo_len(&app, &path), steps);
}
