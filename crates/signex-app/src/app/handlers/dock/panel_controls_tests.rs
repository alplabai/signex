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

/// A value typed for a sheet that closed meanwhile goes nowhere, and one that
/// is what the sheet holds already leaves it clean with no undo step.
#[test]
fn a_typed_value_marks_only_an_open_sheet_it_changes() {
    let (_dir, mut app, a, b) = two_sheets();
    let drawn_by = |value: &str| signex_engine::Command::SetTitleBlockField {
        key: "drawn_by".into(),
        value: value.into(),
    };
    app.apply_command_to_sheet(&b, drawn_by("X"));
    assert!(app.document_state.is_document_dirty(&b));
    assert!(app.document_state.engines[&b].can_undo());
    app.document_state.mark_document_clean(&b);

    app.apply_command_to_sheet(&b, drawn_by("X"));
    assert!(!app.document_state.is_document_dirty(&b), "the same value");

    app.document_state.remove_engine(&b);
    app.apply_command_to_sheet(&b, drawn_by("Y"));
    assert!(!app.document_state.is_document_dirty(&b), "closed");
    assert!(!app.document_state.is_document_dirty(&a));
}
