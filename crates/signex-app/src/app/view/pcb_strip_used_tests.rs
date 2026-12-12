//! #3740: with Used On, the layer strip and the Layers panel read the
//! layers a board uses from one walk of the board per revision, not one per
//! view pass and per panel refresh.

use std::path::PathBuf;
use std::sync::Arc;

use signex_renderer::pcb::PcbLayerView;
use signex_types::pcb::PcbBoard;

use crate::app::Signex;
use crate::app::state::document_memos::{DocumentMemos, USED_LAYER_WALKS};

/// How many boards this thread walked for their used layers.
fn walks() -> usize {
    USED_LAYER_WALKS.with(std::cell::Cell::get)
}

/// A new two-layer board.
fn board() -> PcbBoard {
    signex_types::project::SetupProfile::Standard
        .rules_on(2)
        .new_board()
}

#[test]
fn a_board_is_walked_once_per_revision() {
    let memos = DocumentMemos::default();
    let board = board();
    let path = PathBuf::from("used.snxpcb");
    let before = walks();
    let first = memos.used_layers(&path, 7, &board);
    let again = memos.used_layers(&path, 7, &board);
    assert_eq!(walks() - before, 1, "the same revision is not walked again");
    assert!(Arc::ptr_eq(&first, &again));
    let _ = memos.used_layers(&path, 8, &board);
    assert_eq!(walks() - before, 2, "a new revision is walked again");
}

#[test]
fn the_strip_and_the_layers_panel_share_one_walk() {
    let (mut app, _boot) = Signex::new();
    let path = PathBuf::from("used.snxpcb");
    app.open_pcb_tab(path.clone(), "used".into(), board());
    let mut view = PcbLayerView::default();
    view.set_used_only(true);
    app.ui_state
        .pcb_layer_views
        .insert(path.clone(), view.clone());
    let before = walks();
    app.refresh_pcb_layers_panel();
    let board = app.active_pcb().expect("the board is open");
    let strip = app
        .used_layers_for(&path, board, &view)
        .expect("Used On is on");
    let _ = app.used_layers_for(&path, board, &view);
    assert_eq!(walks() - before, 1, "one walk for the panel and two views");
    let panel = app.document_view.panel_ctx.pcb_layers.used.as_ref();
    assert!(panel.is_some_and(|panel| Arc::ptr_eq(panel, &strip)));
}
