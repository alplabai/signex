//! #3499: the Tools rows open the pad shapes dialog on the board in view
//! with its preview and change nothing; OK runs the change as one undo
//! step; Restore puts the rings back on the layers picked.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use uuid::Uuid;

use super::preview::tests::board;
use super::preview::totals;
use super::{PadShapesMode, PadShapesMsg, PadShapesScopeChoice};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("rings.snxpcb");
    app.open_pcb_tab(path.clone(), "rings".into(), board());
    (app, path)
}

fn run(app: &mut Signex, command: &str) {
    let id = AppCommandId::new(command).expect("a catalog id");
    let _ = app.update(Message::Menu(MenuMessage::Command(id)));
}

fn send(app: &mut Signex, msg: PadShapesMsg) {
    let _ = app.update(Message::from(msg));
}

fn live<'a>(app: &'a Signex, path: &Path) -> &'a PcbBoard {
    app.document_state.pcb_board(path).expect("board")
}

fn removed_count(board: &PcbBoard) -> usize {
    let vias: usize = board.vias.iter().map(|v| v.removed_rings.len()).sum();
    let pads: usize = (board.footprints.iter().flat_map(|f| &f.pads))
        .map(|p| p.removed_rings.len())
        .sum();
    vias + pads
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("engine")
        .undo_len()
}

#[test]
fn the_tools_row_opens_a_preview_and_ok_is_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run(&mut app, "remove_unused_pad_shapes");
    let state = app
        .ui_state
        .pad_shapes
        .as_deref()
        .expect("the dialog opens");
    assert_eq!(state.mode, PadShapesMode::Remove);
    assert_eq!(
        state.scope,
        PadShapesScopeChoice::WholeBoard,
        "nothing selected"
    );
    assert_eq!(totals(state), (5, 2));
    assert_eq!(
        removed_count(live(&app, &path)),
        0,
        "the preview changes nothing"
    );
    let before = undo_len(&app, &path);
    send(&mut app, PadShapesMsg::ExecuteRequested);
    assert!(app.ui_state.pad_shapes.is_none(), "OK closes the dialog");
    assert_eq!(removed_count(live(&app, &path)), 7);
    assert_eq!(undo_len(&app, &path), before + 1, "one undo step");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        removed_count(live(&app, &path)),
        0,
        "undo puts every ring back"
    );
}

#[test]
fn the_selection_scope_and_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    app.select_pcb_items(&[ItemRef::Via(Uuid::from_u128(30))]);
    run(&mut app, "remove_unused_pad_shapes");
    let state = app
        .ui_state
        .pad_shapes
        .as_deref()
        .expect("the dialog opens");
    assert_eq!(state.scope, PadShapesScopeChoice::Selection);
    assert_eq!(totals(state), (1, 0), "via 30 on Inner 2");
    assert_eq!(
        state.chosen_nets.len(),
        1,
        "its net is ticked for Chosen nets"
    );
    send(&mut app, PadShapesMsg::CancelRequested);
    assert!(app.ui_state.pad_shapes.is_none());
    assert_eq!(
        removed_count(live(&app, &path)),
        0,
        "Cancel changes nothing"
    );
}

#[test]
fn restore_puts_the_rings_back_on_the_layer_picked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run(&mut app, "remove_unused_pad_shapes");
    send(&mut app, PadShapesMsg::ExecuteRequested);
    run(&mut app, "restore_pad_shapes");
    let inner_1 = CopperLayer::Inner(InnerCopper::new(1).expect("inner 1"));
    send(&mut app, PadShapesMsg::LayerToggled(inner_1));
    let state = app
        .ui_state
        .pad_shapes
        .as_deref()
        .expect("the dialog opens");
    assert_eq!(state.mode, PadShapesMode::Restore);
    assert_eq!(totals(state), (2, 1), "Inner 1 only");
    send(&mut app, PadShapesMsg::ExecuteRequested);
    assert_eq!(
        removed_count(live(&app, &path)),
        4,
        "Inner 2's rings stay off"
    );
}

#[test]
fn a_board_that_changed_gets_a_new_preview_before_ok_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run(&mut app, "remove_unused_pad_shapes");
    let shown = app.ui_state.pad_shapes.as_mut().expect("the dialog opens");
    shown.revision = shown.revision.wrapping_sub(1);
    send(&mut app, PadShapesMsg::ExecuteRequested);
    let state = app.ui_state.pad_shapes.as_deref().expect("stays open");
    assert_eq!(state.problem, Some(super::PadShapesProblem::Stale));
    assert_eq!(removed_count(live(&app, &path)), 0, "nothing ran");
}
