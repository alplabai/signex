//! #3915: `restore_revisions` puts a board back to a revision as one undo
//! step that one Undo reverses, never over unsaved work without
//! `allow_dirty`, and never over a value typed or a route drawn on it.

use std::path::{Path, PathBuf};

use pcb_geom::{ClickMode, ItemRef};
use serde_json::json;
use signex_engine::pcb::BoardCommand;
use signex_i18n::RenderTranslatable;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::project_name_tests::project_app;
use super::{CommandArgs, CommandOutcome};
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::panels::pcb_primitive_properties::{PrimitiveField, PrimitiveTarget};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};
use crate::pcb_canvas::PcbCanvasMsg;

pub(super) const U1: Uuid = Uuid::from_u128(0x10);
pub(super) const U1_PAD: Uuid = Uuid::from_u128(0x11);

/// U1 at (10, 10) with one SMD pad on its origin.
pub(super) fn board() -> PcbBoard {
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
pub(super) fn app_with_board(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board());
    (app, path)
}

pub(super) fn held_board(app: &Signex, path: &Path) -> PcbBoard {
    app.document_state.pcb_board(path).expect("board").clone()
}

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state
        .board_engine(path)
        .expect("engine")
        .revision()
}

pub(super) fn undo_len(app: &Signex, path: &Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("engine")
        .undo_len()
}

pub(super) fn u1_x(app: &Signex, path: &Path) -> f64 {
    let board = app.document_state.pcb_board(path).expect("board");
    board.footprints[0].position.x
}

/// The person moves U1 to `x`: one board undo step.
pub(super) fn move_u1(app: &mut Signex, path: &Path, x: f64) {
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
        Some("Command client: restore_revisions on board.snxpcb")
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

/// The refusal's text; panics when the restore was not refused.
pub(super) fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

pub(super) fn typed_x(app: &Signex) -> Option<String> {
    let panel = &app.interaction_state.pcb_primitive;
    panel.drafts.get(&PrimitiveField::X).cloned()
}

#[test]
fn a_value_typed_in_board_properties_stops_a_restore_and_stays_typed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    let before = revision(&app, &path);
    move_u1(&mut app, &path, 20.0);
    let pad = ItemRef::Pad {
        footprint: U1,
        pad: U1_PAD,
    };
    app.select_pcb_items(&[pad]);
    let target = PrimitiveTarget {
        board: path.clone(),
        items: vec![pad],
    };
    let typed = PcbPrimitiveMsg::FieldTyped {
        target: target.clone(),
        field: PrimitiveField::X,
        text: "5".into(),
    };
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbPrimitive(
        typed,
    ))));
    assert_eq!(typed_x(&app).as_deref(), Some("5"), "typed, not entered");
    let held = held_board(&app, &path);
    let (steps, at) = (undo_len(&app, &path), revision(&app, &path));

    // `allow_dirty` lets the unsaved move go; the typed value is in no step.
    let reason = refusal(restore(&mut app, &path, before, true));
    assert!(reason.contains("typing"), "{reason}");
    assert_eq!(held_board(&app, &path), held, "the board is unchanged");
    assert_eq!((undo_len(&app, &path), revision(&app, &path)), (steps, at));
    assert_eq!(typed_x(&app).as_deref(), Some("5"), "the typed value stays");
    let panel = &app.interaction_state.pcb_primitive;
    assert_eq!(panel.draft_target.as_ref(), Some(&target));
}

/// The person arms Place Track and clicks once: a route run under way on
/// the board in front.
pub(super) fn begin_track_run(app: &mut Signex) {
    let track = AppCommandId::new("place_board_track").expect("a catalog id");
    let _ = app.update(Message::Menu(MenuMessage::Command(track)));
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at: Point::new(2.0, 2.0),
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
}

#[test]
fn a_route_being_drawn_on_the_board_stops_a_restore() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    let before = revision(&app, &path);
    move_u1(&mut app, &path, 20.0);
    begin_track_run(&mut app);
    let run = |app: &Signex| {
        let session = app.interaction_state.pcb_tool.as_ref();
        session.map(|s| (s.path.clone(), s.points.clone()))
    };
    let drawn = run(&app).expect("the Track tool is armed");
    assert_eq!(drawn.0, path);
    assert!(!drawn.1.is_empty(), "the first click starts the run");
    let held = held_board(&app, &path);
    let steps = undo_len(&app, &path);

    let reason = refusal(restore(&mut app, &path, before, true));
    assert!(reason.contains("drawing"), "{reason}");
    assert_eq!(held_board(&app, &path), held, "the board is unchanged");
    assert_eq!(undo_len(&app, &path), steps);
    assert_eq!(run(&app), Some(drawn), "the run goes on where it was");
}

/// A restore refused for the person busy on a board names the
/// board's file before the busy words, as the lease refusal names it.
/// Fails without the fix: the reason is the busy words alone.
#[test]
fn a_board_busy_refusal_names_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    let before = revision(&app, &path);
    move_u1(&mut app, &path, 20.0);
    begin_track_run(&mut app);
    let held = held_board(&app, &path);

    let reason = refusal(restore(&mut app, &path, before, true));
    assert_eq!(
        reason,
        "board.snxpcb: the person is drawing on this board; try again when the shape is done"
    );
    assert_eq!(held_board(&app, &path), held, "the board is unchanged");
}
