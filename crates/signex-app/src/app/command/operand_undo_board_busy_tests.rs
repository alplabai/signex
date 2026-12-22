//! #4182: a command client's `undo` / `redo document=<board>`
//! waits for the person's work on that board, on the one decision `revert`
//! and `restore_revisions` ask (`Signex::board_busy_refusal`): a route or
//! shape being drawn, a value typed in Properties, a move armed, or a board
//! sketch open. The refusal names the board file and nothing moves. The
//! person's own board Undo is not asked. Each refusal test fails on
//! 0b42a9c50, where the step runs.

use std::path::Path;

use pcb_geom::ItemRef;

use super::agent_edit_restore_board_tests::{
    U1, U1_PAD, app_with_board, begin_track_run, board, held_board, move_u1, refusal, typed_x,
    u1_x, undo_len,
};
use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::library::editor::footprint::test_support as fp;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::panels::pcb_primitive_properties::{PrimitiveField, PrimitiveTarget};
use crate::panels::{PanelMsg, PcbPrimitiveMsg};

const DRAWING: &str =
    "board.snxpcb: the person is drawing on this board; try again when the shape is done";

/// `undo` (`undo`, else `redo`) `document=<path>` from a command client.
fn step(app: &mut Signex, path: &Path, undo: bool) -> CommandOutcome {
    let command = AppCommandId::new(if undo { "undo" } else { "redo" }).expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands");
    app.run_operands_settled(&command, &args).0
}

/// What a step would move: the board, its revision, its undo depth and
/// whether it has a step to redo.
fn held(app: &Signex, path: &Path) -> (signex_types::pcb::PcbBoard, u64, usize, bool) {
    let engine = app.document_state.board_engine(path).expect("engine");
    let (revision, redo) = (engine.revision(), engine.can_redo());
    (held_board(app, path), revision, undo_len(app, path), redo)
}

/// The person types X = 5 into Properties for U1's pad, not entered.
fn type_x(app: &mut Signex, path: &Path) {
    let pad = ItemRef::Pad {
        footprint: U1,
        pad: U1_PAD,
    };
    app.select_pcb_items(&[pad]);
    let target = PrimitiveTarget {
        board: path.to_path_buf(),
        items: vec![pad],
    };
    let typed = PcbPrimitiveMsg::FieldTyped {
        target,
        field: PrimitiveField::X,
        text: "5".into(),
    };
    let panel = PanelMsg::PcbPrimitive(typed);
    let _ = app.update(Message::Dock(DockMessage::Panel(panel)));
    assert_eq!(typed_x(app).as_deref(), Some("5"), "typed, not entered");
}

#[test]
fn undo_by_document_waits_while_the_person_draws_on_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    move_u1(&mut app, &path, 20.0);
    begin_track_run(&mut app);
    let run = |app: &Signex| {
        let session = app.interaction_state.pcb_tool.as_ref();
        session.map(|s| (s.path.clone(), s.points.clone()))
    };
    let drawn = run(&app).expect("the Track tool is armed");
    let before = held(&app, &path);

    assert_eq!(refusal(step(&mut app, &path, true)), DRAWING);
    assert_eq!(held(&app, &path), before, "nothing moved");
    assert_eq!(run(&app), Some(drawn), "the run goes on where it was");
}

#[test]
fn redo_by_document_waits_while_the_person_draws_on_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    move_u1(&mut app, &path, 20.0);
    assert_eq!(step(&mut app, &path, true), CommandOutcome::Ran, "undone");
    assert_eq!(u1_x(&app, &path), 10.0);
    begin_track_run(&mut app);
    let before = held(&app, &path);

    assert_eq!(refusal(step(&mut app, &path, false)), DRAWING);
    assert_eq!(held(&app, &path), before, "nothing moved");
    assert_eq!(u1_x(&app, &path), 10.0, "the move stays undone");
}

#[test]
fn undo_by_document_waits_while_the_person_types_into_board_properties() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    move_u1(&mut app, &path, 20.0);
    type_x(&mut app, &path);
    let before = held(&app, &path);

    assert_eq!(
        refusal(step(&mut app, &path, true)),
        "board.snxpcb: the person is typing into an item of this board; try again when done"
    );
    assert_eq!(held(&app, &path), before, "nothing moved");
    assert_eq!(typed_x(&app).as_deref(), Some("5"), "the typed value stays");
}

#[test]
fn undo_by_document_waits_while_the_person_has_a_move_armed_on_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    move_u1(&mut app, &path, 20.0);
    assert!(app.arm_pcb_move(true), "Move arms on the board in front");
    let carry = |app: &Signex| {
        app.interaction_state
            .pcb_carry
            .as_ref()
            .map(|c| c.path.clone())
    };
    assert_eq!(
        carry(&app),
        Some(path.clone()),
        "Move is armed on the board"
    );
    let before = held(&app, &path);

    assert_eq!(
        refusal(step(&mut app, &path, true)),
        "board.snxpcb: the person has a move armed on this board; try again when it is done"
    );
    assert_eq!(held(&app, &path), before, "nothing moved");
    assert_eq!(carry(&app), Some(path), "the move stays armed");
}

#[test]
fn undo_by_document_waits_while_the_board_has_its_sketch_open() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    move_u1(&mut app, &path, 20.0);
    let session = crate::app::BoardSketchSession::open(&path, &board());
    app.interaction_state.board_sketch = Some(session);
    let before = held(&app, &path);

    assert_eq!(
        refusal(step(&mut app, &path, true)),
        "board.snxpcb has its board sketch open; nothing was changed. Ask the person to close it"
    );
    assert_eq!(held(&app, &path), before, "nothing moved");
    let sketch = app.interaction_state.board_sketch.as_ref();
    assert!(
        sketch.is_some_and(|s| s.board_path == path),
        "the sketch stays open"
    );
}

/// The person draws a line in the board's open sketch: a step of the
/// sketch's own history, not of the board's.
fn sketch_a_line(app: &mut Signex, path: &Path) {
    let session = app.interaction_state.board_sketch.as_mut();
    fp::arm_sketch_line(&mut session.expect("the sketch is open").editor.gui.state);
    let mut edit = |msg: FootprintEditorMsg| {
        let event = LibraryMessage::PrimitiveEditorEvent {
            path: path.to_path_buf(),
            msg: PrimitiveEdit::Footprint(msg),
        };
        let task = app.update(Message::Library(event));
        crate::task_driver::TaskDriver::new()
            .settle(app, task)
            .expect("settled");
    };
    for x_mm in [0.0, 10.0] {
        edit(FootprintEditorMsg::SketchToolClick {
            x_mm,
            y_mm: 0.0,
            snap_id: None,
        });
    }
    edit(FootprintEditorMsg::ToolEscape);
}

/// A command client's step moves the board's own history: with no board
/// step it is "Nothing to undo", even while the open sketch has steps of
/// its own.
#[test]
fn undo_by_document_of_a_board_with_no_step_under_a_sketched_line_is_nothing_to_undo() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    let session = crate::app::BoardSketchSession::open(&path, &board());
    app.interaction_state.board_sketch = Some(session);
    sketch_a_line(&mut app, &path);
    assert_eq!(
        app.board_sketch_history(&path),
        Some((true, false)),
        "the sketch has a step"
    );
    let before = held(&app, &path);
    assert_eq!(before.2, 0, "the board has no step");

    assert_eq!(refusal(step(&mut app, &path, true)), "Nothing to undo");
    assert_eq!(held(&app, &path), before, "nothing moved");
    assert_eq!(
        app.board_sketch_history(&path),
        Some((true, false)),
        "the sketch's step stays"
    );
}

/// (c) The person's own board Undo is not asked: it steps the board under
/// the typed Properties value and drops it, as on 0b42a9c50.
#[test]
fn the_persons_own_board_undo_still_steps_under_typed_properties() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir);
    move_u1(&mut app, &path, 20.0);
    type_x(&mut app, &path);

    assert!(app.step_board_history(&path, true), "the person's Undo ran");
    assert_eq!(u1_x(&app, &path), 10.0, "the move went back");
    assert_eq!(typed_x(&app), None, "the step dropped the draft");
}
