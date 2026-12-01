//! #2916: a pending edit on a background sheet never touches an open board.
//! Sheets open from `.snxsch` and boards from `.snxpcb`, and a board lives in
//! `boards` under its own path, so no sheet edit can reach it.

use super::note_draft_persist_tests::two_sheets;
use crate::app::handlers::document_files::save_async_tests::empty_board;

#[test]
fn a_background_sheet_edit_leaves_an_open_board_as_it_was() {
    let (dir, mut app, _a, b) = two_sheets();
    let board_path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(board_path.clone(), "board".into(), empty_board());
    let uuid = app.document_state.boards[&board_path].board().uuid;
    // The board tab is in front; `b` is a sheet that is not the active one.
    assert_ne!(app.document_state.active_path.as_deref(), Some(b.as_path()));
    let boards = app.document_state.boards.len();
    let tabs = app.document_state.tabs.len();

    app.apply_command_to_sheet(
        &b,
        signex_engine::Command::SetTitleBlockField {
            key: "drawn_by".into(),
            value: "X".into(),
        },
    );

    let drawn_by = app.document_state.engines[&b]
        .document()
        .title_block
        .get("drawn_by")
        .cloned();
    assert_eq!(drawn_by.as_deref(), Some("X"), "the edit reached the sheet");
    assert_eq!(app.document_state.boards.len(), boards);
    assert_eq!(app.document_state.boards[&board_path].board().uuid, uuid);
    assert_eq!(app.document_state.tabs.len(), tabs);
    assert!(app.document_state.tab_board_engine(tabs - 1).is_some());
}
