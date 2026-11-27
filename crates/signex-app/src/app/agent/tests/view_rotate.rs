//! #2550 (Caner, 2026-11-27): `view_rotate` is GUI-only; an attached agent
//! turns the view of the board it names through the window-layout route, in
//! the window that shows that board, with its `degrees`, and reads the angle
//! back. Headless, `document_info` answers no angle.

use serde_json::json;

use super::{app_in, call};
use crate::app::Signex;

/// [`app_in`] with the project listing `board.snxpcb`, written to disk.
fn app_with_board(dir: &std::path::Path) -> (Signex, std::path::PathBuf) {
    let mut app = app_in(dir);
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    let file = dir.join("board.snxpcb");
    std::fs::write(&file, text).expect("write board");
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    (app, file)
}

/// Open the board in the main window's tab, as the person's window shows it.
fn show_board(app: &mut Signex, file: &std::path::Path) {
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    app.open_pcb_tab(file.to_path_buf(), "board.snxpcb".into(), board);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
}

#[test]
fn an_agent_turns_the_named_boards_view_in_its_window_and_reads_the_angle() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = app_with_board(dir.path());
    show_board(&mut app, &file);
    let doc = file.display().to_string();

    let reply = call(
        &mut app,
        "view_rotate",
        json!({"document": doc, "degrees": "-127"}),
    );

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["view_rotation_deg"], 233.0, "{reply}");
    assert!(reply["data"]["document"].is_string(), "{reply}");
    let angle = app.interaction_state.pcb_canvas.view_rotation_deg();
    assert_eq!(angle, 233.0, "the window's board turned");
    let info = call(&mut app, "document_info", json!({"document": doc}));
    assert_eq!(info["data"]["view_rotation_deg"], 233.0, "{info}");

    let quarter = call(&mut app, "view_rotate", json!({"document": doc}));
    assert_eq!(quarter["data"]["view_rotation_deg"], 323.0, "{quarter}");
}

#[test]
fn a_board_no_window_shows_is_refused_and_does_not_turn() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = app_with_board(dir.path());
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let doc = file.display().to_string();

    let reply = call(
        &mut app,
        "view_rotate",
        json!({"document": doc, "degrees": "45"}),
    );

    assert_eq!(reply["status"], "refused", "{reply}");
    let why = reply["reason"].as_str().unwrap_or_default();
    assert!(why.starts_with("No window shows"), "{why}");
    assert_eq!(app.interaction_state.pcb_canvas.view_rotation_deg(), 0.0);
}

/// A sheet is not a board, and a bare call names no board: both refused.
#[test]
fn view_rotate_names_a_board_on_the_channel() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = app_with_board(dir.path());
    show_board(&mut app, &file);

    let sheet = dir.path().join("a.snxsch").display().to_string();
    let reply = call(&mut app, "view_rotate", json!({"document": sheet}));
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(
        reply["reason"]
            .as_str()
            .is_some_and(|why| why.contains("is not a board")),
        "{reply}"
    );

    let bare = call(&mut app, "view_rotate", json!({"degrees": "90"}));
    assert_eq!(bare["status"], "refused", "{bare}");
    assert!(
        bare["reason"]
            .as_str()
            .is_some_and(|why| why.contains("needs an explicit `document`")),
        "{bare}"
    );
    assert_eq!(app.interaction_state.pcb_canvas.view_rotation_deg(), 0.0);
}

/// With no window, as in a headless run, the board has no view angle.
#[test]
fn document_info_answers_no_view_angle_without_a_window() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = app_with_board(dir.path());
    show_board(&mut app, &file);
    app.ui_state.main_window_id = None;

    let doc = file.display().to_string();
    let info = call(&mut app, "document_info", json!({"document": doc}));

    assert_eq!(info["status"], "answered", "{info}");
    assert!(info["data"]["view_rotation_deg"].is_null(), "{info}");
}
