//! End to end (#4141): a route through the real `signex-cli` binary,
//! headless, beside a pour whose fill fails answers `"drc": null` with an
//! `incomplete` `drc_coverage`, and its result line's Messages say so
//! once; the same pour shelved answers as before, with no `drc_coverage`.

use crate::support;

use std::path::Path;

use serde_json::{Value, json};
use support::{jsonl, pins_fixture, run_cli, temp_root};
use uuid::Uuid;

/// A footprint `P<n>` holding one round 1 mm top pad at (`x`, `y`).
fn pad(n: u128, x: f64, y: f64, net: (u32, &str)) -> Value {
    json!({
        "uuid": Uuid::from_u128(0x100 + n), "reference": format!("P{n}"), "value": "",
        "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": x, "y": y},
        "pads": [{
            "uuid": Uuid::from_u128(0x200 + n), "number": "1", "pad_type": "smd",
            "shape": "circle", "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": net.0, "name": net.1}
        }]
    })
}

/// `board_route.rs`'s board (net A's P1 at (0, 0) and P2 at (10, 0), net
/// B's P3 between them) with a net-A top pour over the route's way,
/// hatched finer than a fill draws, so its fill fails; `shelved` shelves
/// it. The pour repeats `signex-app`'s `failed_pour_fixture`. The board
/// has no outline of its own.
pub(crate) fn write_board(path: &Path, shelved: bool) {
    write_encoded(path, board(shelved));
}

/// [`write_board`] with a board outline on the pour's corners, enclosing
/// the parts: a DRC run of it leaves no edge rule unchecked (#4095).
pub(crate) fn write_outlined_board(path: &Path, shelved: bool) {
    let mut board = board(shelved);
    board.outline = OUTLINE
        .map(|(x, y)| signex_types::pcb::Point { x, y })
        .to_vec();
    write_encoded(path, board);
}

/// The pour's corners, around the three parts.
const OUTLINE: [(f64, f64); 4] = [(-2.0, -3.0), (12.0, -3.0), (12.0, 3.0), (-2.0, 3.0)];

/// [`write_board`]'s board.
fn board(shelved: bool) -> signex_types::pcb::PcbBoard {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}, {"number": 2, "name": "B"}],
        "footprints": [
            pad(1, 0.0, 0.0, (1, "A")),
            pad(2, 10.0, 0.0, (1, "A")),
            pad(3, 5.0, 0.0, (2, "B"))
        ],
        "zones": [{
            "uuid": Uuid::from_u128(4001), "net": 1, "layer": "TopCopper",
            "fill_type": "pour", "clearance": 0.5, "fill_mode": "hatched",
            "hatch_width": 0.000_001, "hatch_gap": 0.000_001, "shelved": shelved,
            "outline": OUTLINE.map(|(x, y)| json!({"x": x, "y": y})),
        }]
    }))
    .expect("a board")
}

/// Write `board` to `path` as a `.snxpcb`.
fn write_encoded(path: &Path, board: signex_types::pcb::PcbBoard) {
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write board");
}

/// List `filename` as the fixture project's board.
pub(crate) fn set_board(project: &Path, filename: &str) {
    let mut data = signex_types::project::parse_project(project).expect("project");
    data.pcb_file = Some(filename.into());
    signex_types::project::write_project(project, &data).expect("project");
}

/// The route line of a headless run of P1.1 to P2.1 on the board.
fn routed(shelved: bool) -> Value {
    let (_guard, root) = temp_root();
    let fx = pins_fixture(&root);
    write_board(&fx.dir.join("board.snxpcb"), shelved);
    set_board(&fx.project, "board.snxpcb");
    let out = run_cli(
        &["run", fx.project.to_str().unwrap()],
        jsonl(&[
            json!({"id": "open_document", "args": {"path": "board.snxpcb"}}),
            json!({"id": "place_board_route", "args": {
                "document": "board.snxpcb", "start": "P1.1", "end": "P2.1"
            }}),
        ]),
    );
    assert_eq!(out.code, Some(0), "{}\n{}", out.stdout, out.stderr);
    out.lines[1].clone()
}

#[test]
fn a_route_beside_a_failed_pour_answers_incomplete() {
    let route = routed(false);

    assert_eq!(route["status"], "answered", "{route}");
    let data = &route["data"];
    assert_eq!(data.get("drc"), Some(&Value::Null), "{route}");
    let coverage = &data["drc_coverage"];
    assert_eq!(coverage["status"], "incomplete", "{route}");
    let pour = (coverage["reasons"].as_array().expect("reasons").iter())
        .any(|r| r["pass"] == "after" && r["code"] == "drc-note-pour-not-filled");
    assert!(pour, "the failed pour is a reason: {route}");
    assert!(coverage["partial_findings"].is_array(), "{route}");
    let reason = (coverage["reasons"][0]["message"].as_str()).expect("the reason's message");
    assert!(reason.ends_with(HATCH_FIX), "{reason}");
    let said: Vec<&Value> = (route["messages"].as_array().expect("messages").iter())
        .filter(|m| {
            m["message"]
                .as_str()
                .is_some_and(|text| text.contains("DRC of the new copper is incomplete"))
        })
        .collect();
    assert_eq!(said.len(), 1, "one line: {}", route["messages"]);
    assert_eq!(said[0]["level"], "WARN", "{}", route["messages"]);
    let line = said[0]["message"].as_str().unwrap_or_default();
    assert!(
        line.contains(reason),
        "the whole reason, its fix included, is said: {line}"
    );
}

/// The end of the failed hatch's reason: what to do about it.
const HATCH_FIX: &str = "widen the hatch width or gap";

#[test]
fn a_route_beside_a_shelved_pour_answers_as_before() {
    let route = routed(true);

    assert_eq!(route["status"], "answered", "{route}");
    assert!(route["data"]["drc"].is_array(), "{route}");
    assert!(route["data"].get("drc_coverage").is_none(), "{route}");
}
