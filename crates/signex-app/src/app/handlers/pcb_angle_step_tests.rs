//! #3672: the board angle step. Board Properties ▸ Grids ▸ Angle step sets
//! it as one Board options undo step that marks the board changed, and the
//! Component view's typed Rotation lands on it while it is on.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_engine::pcb::component::LocationField;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::AngleStep;
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::panels::{ComponentField, PanelMsg, PcbBoardMsg, PcbComponentMsg};

const U1: Uuid = Uuid::from_u128(0x10);

/// U1 at (10, 10), not turned, with one SMD pad on its origin.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.27},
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

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

fn panel(app: &mut Signex, msg: PcbBoardMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbBoard(msg))));
}

fn step(app: &Signex, path: &Path) -> AngleStep {
    let board = app.document_state.pcb_board(path).expect("board");
    board.options.angle_step
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    let engine = app.document_state.board_engine(path).expect("engine");
    engine.undo_len()
}

fn u1_rotation(app: &Signex, path: &Path) -> f64 {
    let board = app.document_state.pcb_board(path).expect("board");
    let u1 = board.footprints.iter().find(|f| f.uuid == U1).unwrap();
    u1.rotation
}

/// Type `text` into U1's Rotation row of the Component view and press Enter.
fn type_rotation(app: &mut Signex, path: &Path, text: &str) {
    let _ = app
        .with_pcb_selection(|sel, board| sel.select_items(board, &[ItemRef::Footprint(U1)]))
        .expect("the board is in view");
    app.sync_pcb_board_summary();
    let field = ComponentField::Location(LocationField::Rotation);
    let _ = app.handle_pcb_component(&PcbComponentMsg::FieldTyped {
        board: path.to_path_buf(),
        footprints: vec![U1],
        field: field.clone(),
        text: text.into(),
    });
    let _ = app.handle_pcb_component(&PcbComponentMsg::FieldSubmitted {
        board: path.to_path_buf(),
        footprints: vec![U1],
        field,
    });
}

#[test]
fn the_angle_step_pick_is_one_undo_step_that_marks_the_board_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    assert_eq!(step(&app, &path), AngleStep::Off);
    assert_eq!(app.document_state.dirty_document_count(), 0);
    let before = undo_len(&app, &path);

    panel(&mut app, PcbBoardMsg::AngleStepPicked(AngleStep::Deg15));
    assert_eq!(step(&app, &path), AngleStep::Deg15);
    assert_eq!(undo_len(&app, &path), before + 1, "one undo step");
    assert_eq!(app.document_state.dirty_document_count(), 1);
    let summary = app.document_view.panel_ctx.pcb_board.as_deref();
    let shown = summary.map(|s| s.options.angle_step);
    assert_eq!(shown, Some(AngleStep::Deg15), "the panel reads it");

    // The step already set makes no step.
    panel(&mut app, PcbBoardMsg::AngleStepPicked(AngleStep::Deg15));
    assert_eq!(undo_len(&app, &path), before + 1);

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(step(&app, &path), AngleStep::Off);
}

#[test]
fn the_angle_step_pick_acts_on_the_board() {
    assert!(PcbBoardMsg::AngleStepPicked(AngleStep::Deg5).acts_on_board());
}

#[test]
fn a_typed_rotation_rounds_to_the_step_while_it_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    panel(&mut app, PcbBoardMsg::AngleStepPicked(AngleStep::Deg15));
    type_rotation(&mut app, &path, "37");
    assert_eq!(u1_rotation(&app, &path), 30.0);
    type_rotation(&mut app, &path, "359°");
    assert_eq!(u1_rotation(&app, &path).to_bits(), 0.0f64.to_bits());
}

#[test]
fn a_typed_rotation_is_exact_with_the_step_off() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    type_rotation(&mut app, &path, "37");
    assert_eq!(u1_rotation(&app, &path), 37.0);
}
