//! #2629: every board Tools row, Repour and Tune picked in an undocked
//! board window edit that window's board, never the board the main window
//! shows.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::panel_scope::{app_with_main, run_in, undock};
use super::*;

/// A board with one teardrop and one unfilled pour, both on GND.
fn board_with_a_teardrop_and_an_unfilled_pour(n: u128) -> PcbBoard {
    let outline = json!([{"x": 0.0, "y": 0.0}, {"x": 4.0, "y": 0.0}, {"x": 4.0, "y": 4.0}]);
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(n),
        "nets": [{"number": 1, "name": "GND"}],
        "zones": [
            {"uuid": Uuid::from_u128(n + 1), "net": 1, "net_name": "GND",
             "layer": "TopCopper", "outline": outline, "fill_type": "teardrop"},
            {"uuid": Uuid::from_u128(n + 2), "net": 1, "net_name": "GND",
             "layer": "TopCopper", "outline": outline, "fill_type": "pour",
             "unfilled": true}
        ]
    }))
    .expect("a board")
}

/// Boards `a` (shown in the main window) and `b` (undocked), each with a
/// teardrop and an unfilled pour.
fn two_boards() -> (Signex, PathBuf, PathBuf, iced::window::Id) {
    let mut app = app_with_main();
    let (a, b) = (PathBuf::from("a.snxpcb"), PathBuf::from("b.snxpcb"));
    for (n, path) in [(100, &a), (200, &b)] {
        let board = board_with_a_teardrop_and_an_unfilled_pour(n);
        app.open_pcb_tab(path.clone(), "board".into(), board);
    }
    app.document_state.active_tab = app.document_state.tabs.len() - 2;
    let window = undock(&mut app, &b);
    assert_eq!(app.active_tab_path().as_ref(), Some(&a));
    (app, a, b, window)
}

fn teardrops(app: &Signex, path: &Path) -> usize {
    let board = app.document_state.pcb_board(path).expect("board");
    board.zones.iter().filter(|z| z.is_teardrop()).count()
}

fn unfilled_pours(app: &Signex, path: &Path) -> usize {
    let board = app.document_state.pcb_board(path).expect("board");
    board
        .zones
        .iter()
        .filter(|z| z.is_pour() && z.unfilled)
        .count()
}

#[test]
fn remove_teardrops_in_a_board_window_removes_that_boards_teardrops_only() {
    let (mut app, a, b, window) = two_boards();
    run_in(&mut app, "remove_teardrops", window);
    assert_eq!(teardrops(&app, &b), 0, "the window's board");
    assert_eq!(
        teardrops(&app, &a),
        1,
        "the main window's board is left alone"
    );
    assert_eq!(app.active_tab_path().as_ref(), Some(&a));
}

#[test]
fn repour_all_in_a_board_window_fills_that_boards_pours_only() {
    let (mut app, a, b, window) = two_boards();
    run_in(&mut app, "repour_all", window);
    assert_eq!(unfilled_pours(&app, &b), 0, "the window's board");
    assert_eq!(
        unfilled_pours(&app, &a),
        1,
        "the main window's board is left alone"
    );
}

/// USB_P has a 20 mm track, USB_N a 15 mm one 10 mm away.
fn board_with_a_pair(n: u128) -> PcbBoard {
    let track = |id: u128, y: f64, length: f64, net: u32| {
        json!({
            "uuid": Uuid::from_u128(id), "start": {"x": 0.0, "y": y},
            "end": {"x": length, "y": y}, "width": 0.25, "layer": "TopCopper", "net": net
        })
    };
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(n),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "USB_P"}, {"number": 2, "name": "USB_N"}],
        "segments": [track(n + 1, 0.0, 20.0, 1), track(n + 2, 10.0, 15.0, 2)]
    }))
    .expect("a board")
}

/// The tracks are those selected in the window, not in the main one.
#[test]
fn tuning_in_a_board_window_tunes_the_tracks_selected_there() {
    let tracks_of = |app: &Signex, path: &Path| {
        let board = app.document_state.pcb_board(path).expect("board");
        board.segments.len()
    };
    for id in ["tune_net_length", "tune_diff_pair"] {
        let mut app = app_with_main();
        let (a, b) = (PathBuf::from("a.snxpcb"), PathBuf::from("b.snxpcb"));
        app.open_pcb_tab(a.clone(), "board".into(), board_with_a_pair(100));
        app.open_pcb_tab(b.clone(), "board".into(), board_with_a_pair(200));
        app.document_state.active_tab = app.document_state.tabs.len() - 2;
        let window = undock(&mut app, &b);
        let items = [201, 202].map(|n| pcb_geom::ItemRef::Track(Uuid::from_u128(n)));
        let board = app.document_state.pcb_board(&b).expect("board").clone();
        let revision = app.document_state.pcb_revisions.get(&b).copied();
        let selections = &mut app.interaction_state.pcb_selections;
        let selected = selections.entry(window).or_default();
        selected.sync(Some(&b), revision.unwrap_or(0));
        selected.select_items(&board, &items);

        run_in(&mut app, id, window);

        assert!(tracks_of(&app, &b) > 2, "{id}: the window's board is tuned");
        assert_eq!(tracks_of(&app, &a), 2, "{id}: the main window's is not");
        assert_eq!(app.active_tab_path().as_ref(), Some(&a));
    }
}

/// The bug's other face: with a sheet in the main window the rows did
/// nothing at all. Now they reach the window's board whatever main shows.
#[test]
fn remove_teardrops_in_a_board_window_runs_while_main_shows_no_board() {
    let mut app = app_with_main();
    let b = PathBuf::from("b.snxpcb");
    let board = board_with_a_teardrop_and_an_unfilled_pour(300);
    app.open_pcb_tab(b.clone(), "board".into(), board);
    let window = undock(&mut app, &b);
    run_in(&mut app, "remove_teardrops", window);
    assert_eq!(teardrops(&app, &b), 0);
}
