//! #4114 (docs/DECISIONS.md, 2026-12-20): a route over the agent socket
//! lands at once and is answered once its DRC check lands off the UI
//! thread, exactly once. A board closed meanwhile answers `"drc": null` with
//! the reason; a switch to another document changes nothing of the answer.
//! No ticket, waiting reply or kept outcome is left behind.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{app_in, call_pending, settle_pending};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver as fixture;

/// A footprint `P<n>` holding one round 1 mm top pad of net A at `x`.
fn pad(n: u128, x: f64) -> Value {
    json!({
        "uuid": Uuid::from_u128(0x100 + n), "reference": format!("P{n}"), "value": "",
        "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": x, "y": 0.0},
        "pads": [{
            "uuid": Uuid::from_u128(0x200 + n), "number": "1", "pad_type": "smd",
            "shape": "circle", "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
        }]
    })
}

/// [`app_in`] with the project's board, net A's pads P1 at (0, 0) and P2
/// at (10, 0), written and open in its tab.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_in(dir);
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}],
        "footprints": [pad(1, 0.0), pad(2, 10.0)]
    }))
    .unwrap();
    let text = signex_types::format::SnxPcb::new(board.clone())
        .write_string()
        .expect("encode");
    let path = dir.join("board.snxpcb");
    std::fs::write(&path, text).expect("write board");
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    (app, path)
}

fn route(path: &Path) -> Value {
    json!({"document": path.display().to_string(), "start": "P1.1", "end": "P2.1"})
}

/// Nothing of the answer is left: in flight as before, no waiting reply,
/// no owed check and no outcome kept for a headless run.
fn assert_settled(app: &Signex, in_flight: usize) {
    assert_eq!(app.document_state.agent_edits.in_flight, in_flight);
    assert!(app.agent.waiting.is_empty(), "no reply waits");
    assert!(app.agent.owed_copper.is_empty(), "no check is owed");
    assert!(app.document_state.agent_edits.finished.is_empty());
}

#[test]
fn a_route_on_the_socket_is_answered_once_its_check_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    let tracks = app.document_state.pcb_board(&path).unwrap().segments.len();
    assert!(tracks > 0, "the route landed at once");
    assert_eq!(app.agent.waiting.len(), 1, "its reply waits");
    assert_eq!(app.agent.owed_copper.len(), 1, "for its check");
    assert_eq!(app.document_state.agent_edits.in_flight, in_flight + 1);

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["drc"], json!([]), "{reply}");
    assert_eq!(
        reply["data"]["drc_summary"], "DRC: no new finding on the new copper",
        "{reply}"
    );
    assert!(reply["data"].get("drc_reason").is_none(), "{reply}");
    assert_settled(&app, in_flight);
}

#[test]
fn a_board_closed_before_its_check_lands_is_answered_once_with_null() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    let index = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");
    let _closed = app.close_tab_now(index);
    assert!(!app.document_state.has_pcb_tab(&path), "the board closed");

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    let data = &reply["data"];
    assert_eq!(data.get("drc"), Some(&Value::Null), "{reply}");
    assert_eq!(
        data["drc_reason"], "the board was closed before the check finished",
        "{reply}"
    );
    assert!(data["tracks"].as_array().is_some_and(|t| !t.is_empty()));
    assert_settled(&app, in_flight);
}

#[test]
fn a_switch_to_another_document_leaves_the_answer_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    fixture::activate(&mut app, &dir.path().join("a.snxsch"));

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["drc"], json!([]), "{reply}");
    assert!(reply["data"].get("drc_reason").is_none(), "{reply}");
    assert_settled(&app, in_flight);
}
