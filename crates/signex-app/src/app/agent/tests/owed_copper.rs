//! #4114 (docs/DECISIONS.md, 2026-12-20): a route over the agent socket
//! lands at once and is answered once its DRC check lands off the UI
//! thread, exactly once. A board closed meanwhile answers `"drc": null` with
//! the reason; a switch to another document changes nothing of the answer.
//! No ticket, waiting reply or kept outcome is left behind.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::{app_in, call_pending, call_settled, settle_pending};
use crate::app::Signex;
use crate::app::agent::journal::tests_support::sink_read;
use crate::app::agent::journal::{EditEntry, Journal, Report};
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
    app_with(dir, route_board())
}

/// Net A's pads P1 at (0, 0) and P2 at (10, 0).
pub(super) fn route_board() -> Value {
    json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}],
        "footprints": [pad(1, 0.0), pad(2, 10.0)]
    })
}

/// [`app_in`] with `board` as the project's board, written and open in its
/// tab.
pub(super) fn app_with(dir: &Path, board: Value) -> (Signex, PathBuf) {
    let mut app = app_in(dir);
    let board: PcbBoard = serde_json::from_value(board).unwrap();
    let text = signex_types::format::SnxPcb::new(board.clone())
        .write_string()
        .expect("encode");
    let path = dir.join("board.snxpcb");
    std::fs::write(&path, text).expect("write board");
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    (app, path)
}

pub(super) fn route(path: &Path) -> Value {
    json!({"document": path.display().to_string(), "start": "P1.1", "end": "P2.1"})
}

/// Nothing of the answer is left: in flight as before, no waiting reply,
/// no owed check and no outcome kept for a headless run.
pub(super) fn assert_settled(app: &Signex, in_flight: usize) {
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
    assert!(reply.get("reason").is_none(), "no gate note: {reply}");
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

/// #4383: the check copied the board before these glyphs were on it, so its
/// findings say nothing of the outlines the board has now.
#[test]
fn a_board_with_new_glyphs_before_its_check_lands_is_answered_with_null() {
    use signex_types::pcb_text_face::{DrawnGlyphs, GlyphMiss, GlyphSource};

    let dir = tempfile::tempdir().unwrap();
    let text = Uuid::from_u128(0x40);
    let mut board = route_board();
    board["texts"] = json!([{
        "uuid": text, "text": "AB", "font": "GlyphTestSans",
        "layer": "TopSilkscreen", "position": {"x": 0.0, "y": 20.0}
    }]);
    let (mut app, path) = app_with(dir.path(), board);
    let _task = app.update(crate::app::Message::noop());
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));

    let held = app.document_state.pcb_board(&path).expect("the board");
    let source = GlyphSource::of(&held.texts[0]).expect("a TrueType string");
    let glyphs = DrawnGlyphs::missed(source, GlyphMiss::Unreadable("new".into()));
    let target = pcb_geom::GlyphTarget::Text(text);
    let updates = vec![(target, Some(std::sync::Arc::new(glyphs)))];
    assert!(app.document_state.set_board_glyphs(&path, updates));

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    let data = &reply["data"];
    assert_eq!(data.get("drc"), Some(&Value::Null), "{reply}");
    assert_eq!(
        data["drc_reason"], "the board changed before the check finished",
        "{reply}"
    );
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
    assert!(reply.get("reason").is_none(), "no gate note: {reply}");
    assert_settled(&app, in_flight);
}

/// A save of the board while its check is owed changes no revision: the
/// answer lists the findings as usual.
#[test]
fn a_save_before_the_check_lands_leaves_the_answer_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    crate::test_adapter::saves_to_disk(&mut app);
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    let document = json!({"document": path.display().to_string()});
    let saved = call_settled(&mut app, "save_document", document);
    assert_eq!(saved["status"], "ran", "{saved}");

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["drc"], json!([]), "{reply}");
    assert!(reply["data"].get("drc_reason").is_none(), "{reply}");
    assert!(reply.get("reason").is_none(), "no gate note: {reply}");
    assert_settled(&app, in_flight);
}

/// A Save As or rename moves the owed check with the board (its revision
/// moves with it): the answer is the normal one, not a closed board's.
#[test]
fn a_rename_before_the_check_lands_moves_the_check_with_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    let renamed = dir.path().join("renamed.snxpcb");
    app.rekey_document(&path, &renamed);
    assert!(app.document_state.has_pcb_tab(&renamed), "the tab moved");

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["data"]["drc"], json!([]), "{reply}");
    assert!(reply["data"].get("drc_reason").is_none(), "{reply}");
    assert_settled(&app, in_flight);
}

/// #4485, the issue's steps: a check is owed on the board at `board.snxpcb`
/// at revision R; that board closes; another board, which reached the same
/// R, is saved as `board.snxpcb`. The old check lands stale, never as
/// current; the path's revision is fresh and its engine's agrees.
#[test]
fn a_board_saved_onto_a_path_with_a_check_owed_does_not_make_it_current() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    let owed_at = app.document_state.pcb_revisions.get(&path).copied();
    let index = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");
    let _closed = app.close_tab_now(index);
    // Its unsaved copy was discarded, so the path is free again.
    app.document_state.parked_pcb_boards.remove(&path);
    let other = dir.path().join("other.snxpcb");
    let board: PcbBoard = serde_json::from_value(route_board()).unwrap();
    app.open_pcb_tab(other.clone(), "other.snxpcb".into(), board);
    // Two engines' counters can meet: this board reached R too.
    let owed_at = owed_at.expect("the check was owed at a revision");
    app.document_state
        .pcb_revisions
        .insert(other.clone(), owed_at);

    app.rekey_document(&other, &path);
    assert!(
        app.document_state.has_pcb_tab(&path),
        "saved as the old path"
    );
    let now = app.document_state.pcb_revisions.get(&path).copied();
    assert!(
        now.is_some_and(|now| now > owed_at),
        "{now:?} after {owed_at}"
    );
    let engine = app.document_state.board_engine(&path).map(|e| e.revision());
    assert_eq!(engine, now, "the map and the engine agree");

    let reply = settle_pending(&mut app, pending);
    let data = &reply["data"];
    assert_eq!(data.get("drc"), Some(&Value::Null), "{reply}");
    assert_eq!(
        data["drc_reason"], "the board changed before the check finished",
        "{reply}"
    );
    assert_settled(&app, in_flight);
}

/// #4485: after a Save As the board's next edit is checked and answered as
/// usual: the fresh revision is the one its check is taken at.
#[test]
fn an_edit_after_a_save_as_is_answered_with_its_check() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let saved_as = dir.path().join("saved_as.snxpcb");
    app.rekey_document(&path, &saved_as);
    // The project names the copy as its board, so the channel's document
    // gate (#1924) admits an edit of it.
    app.document_state.projects[0].data.pcb_file = Some("saved_as.snxpcb".into());
    let in_flight = app.document_state.agent_edits.in_flight;

    let pending = call_pending(&mut app, "place_board_quick_route", route(&saved_as));
    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["data"]["drc"], json!([]), "{reply}");
    assert!(reply["data"].get("drc_reason").is_none(), "{reply}");
    assert_settled(&app, in_flight);
}

#[test]
fn a_via_on_the_socket_is_answered_once_its_check_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let in_flight = app.document_state.agent_edits.in_flight;
    let via = json!({"document": path.display().to_string(), "at": "P1.1", "net": "A"});
    let pending = call_pending(&mut app, "place_board_via", via);
    assert_eq!(
        app.agent.owed_copper.len(),
        1,
        "its answer waits for the check"
    );

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(reply["data"]["drc"].is_array(), "{reply}");
    assert!(reply["data"]["drc_summary"].is_string(), "{reply}");
    assert_eq!(reply["data"]["vias"].as_array().map(Vec::len), Some(1));
    assert_settled(&app, in_flight);
}

pub(super) const R1: Uuid = Uuid::from_u128(7);
const TRACK: Uuid = Uuid::from_u128(900);

/// R1 at (10, 10) with its net A pad at (11, 10) and net A's track from
/// (20, 10) onto it; net B's track from (15, 0) to (15, 9).
pub(super) fn drag_board() -> Value {
    let track = |id: Uuid, a: (f64, f64), b: (f64, f64), net: u32| {
        json!({
            "uuid": id, "start": {"x": a.0, "y": a.1}, "end": {"x": b.0, "y": b.1},
            "width": 0.25, "layer": "TopCopper", "net": net
        })
    };
    json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}, {"number": 2, "name": "B"}],
        "footprints": [{
            "uuid": R1, "reference": "R1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(112), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 0.5},
                "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
            }]
        }],
        "segments": [
            track(TRACK, (20.0, 10.0), (11.0, 10.0), 1),
            track(Uuid::from_u128(901), (15.0, 0.0), (15.0, 9.0), 2)
        ]
    })
}

/// A move whose dragged track now crosses net B's: the reply comes once the
/// check lands, with `dragged` and the WARN line in its Messages.
#[test]
fn a_dragging_move_on_the_socket_warns_in_its_reply_once_the_check_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), drag_board());
    let in_flight = app.document_state.agent_edits.in_flight;
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(10.0, 4.0));
    let args = json!({
        "document": path.display().to_string(), "id": R1.to_string(), "at": [at.x, at.y]
    });
    let pending = call_pending(&mut app, "set_footprint_position", args);
    assert_eq!(
        app.agent.owed_copper.len(),
        1,
        "its answer waits for the check"
    );

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    let dragged = reply["data"]["dragged"].as_array().expect("dragged");
    assert!(
        dragged
            .iter()
            .any(|d| d["id"] == TRACK.to_string().as_str()),
        "{reply}"
    );
    let lines: Vec<&str> = (reply["messages"].as_array().expect("messages").iter())
        .filter_map(|line| line["message"].as_str())
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("now touches another net's copper")),
        "{lines:?}"
    );
    assert_settled(&app, in_flight);
}

/// With journals on, the route is one edit line, written as it runs: `ran`,
/// and no second line once the check lands. Its board step has its undo
/// group then, and undoing that step takes the route back.
#[test]
fn a_journaled_route_is_one_ran_line_and_one_undo_group() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    crate::app::agent::journal::tests_support::journals_on(&mut app);
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    let engine = app.document_state.board_engine(&path).expect("the board");
    let group = engine
        .next_undo_group()
        .expect("the route's step has a group");
    assert!(app.document_state.undo_groups.contains_key(&group));

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    let journal = dir.path().join(".signex").join(Journal::Edits.file_name());
    let report: Report<EditEntry> = sink_read(&journal).expect("the edit journal");
    let entries = report.entries;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].command, "place_board_quick_route");
    assert_eq!(entries[0].outcome, "ran");
    // The journal reads sheet revisions; a board line has none either side.
    assert!(entries[0].revision_before.is_none(), "{entries:?}");
    assert!(entries[0].revision_after.is_none(), "{entries:?}");
    let undone = app
        .document_state
        .undo_board(&path)
        .expect("the board undoes");
    assert!(undone, "the route's step is taken back");
    let tracks = app.document_state.pcb_board(&path).unwrap().segments.len();
    assert_eq!(tracks, 0, "the route is gone");
}
