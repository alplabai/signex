//! `query_unrouted_connections`: the ratsnest's lines as data. The lines are
//! the ones the canvas draws, the net filter narrows them, and a board whose
//! nets are all routed lists none. See `docs/CLI.md`, "Board queries".

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_origin::BoardOrigin;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

/// A pad of footprint `fp` at `(0, y)` of its origin, on a net.
fn pad(n: u128, number: &str, y: f64, net: u32, name: &str) -> Value {
    json!({
        "uuid": Uuid::from_u128(n), "number": number, "pad_type": "smd",
        "shape": "rect", "position": {"x": 0.0, "y": y}, "size": {"x": 1.0, "y": 1.0},
        "drill": null, "layers": ["TopCopper"], "net": {"number": net, "name": name}
    })
}

fn footprint(n: u128, reference: &str, x: f64, pads: Vec<Value>) -> Value {
    json!({
        "uuid": Uuid::from_u128(n), "reference": reference, "value": "10k",
        "footprint_id": "R_0603", "position": {"x": x, "y": 10.0}, "rotation": 0.0,
        "layer": "TopCopper", "pads": pads
    })
}

/// R1 at (10, 10), R2 at (20, 10) and C1 at (30, 10), origin (0, 80).
/// GND (pad 1 of R1 and R2) is joined by a track; VCC (pad 2 of R1 and R2)
/// is one unrouted connection; SIG (pad 3 of all three) is two.
fn board(with_unrouted: bool) -> PcbBoard {
    let mut r1 = vec![pad(0x11, "1", -1.0, 1, "GND")];
    let mut r2 = vec![pad(0x21, "1", -1.0, 1, "GND")];
    let mut c1 = Vec::new();
    if with_unrouted {
        r1.extend([pad(0x12, "2", 1.0, 2, "VCC"), pad(0x13, "3", 3.0, 3, "SIG")]);
        r2.extend([pad(0x22, "2", 1.0, 2, "VCC"), pad(0x23, "3", 3.0, 3, "SIG")]);
        c1.push(pad(0x31, "1", 3.0, 3, "SIG"));
    }
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 0, "name": ""}, {"number": 1, "name": "GND"},
                 {"number": 2, "name": "VCC"}, {"number": 3, "name": "SIG"}],
        "footprints": [
            footprint(0x10, "R1", 10.0, r1),
            footprint(0x20, "R2", 20.0, r2),
            footprint(0x30, "C1", 30.0, c1)
        ],
        "segments": [{"uuid": Uuid::from_u128(0x40), "start": {"x": 10.0, "y": 9.0},
                      "end": {"x": 20.0, "y": 9.0}, "width": 0.25,
                      "layer": "TopCopper", "net": 1}]
    }))
    .expect("the fixture board");
    board.options.origin = BoardOrigin::new(Point::new(0.0, 80.0));
    board
}

fn open_board(dir: &tempfile::TempDir, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
    (app, path)
}

fn run(app: &mut Signex, path: &Path, extra: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new("query_unrouted_connections").expect("a catalog id");
    let document = format!("document={}", path.display());
    let mut operands = vec![document.as_str()];
    operands.extend(extra);
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
    app.run_headless_command_in_test(&id, args).0
}

fn answered(app: &mut Signex, path: &Path, extra: &[&str]) -> Value {
    match run(app, path, extra) {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn the_endpoints_are_the_lines_the_canvas_draws() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let held = app.document_state.pcb_board(&path).unwrap().clone();
    app.interaction_state.pcb_ratsnest.refresh(None, &held);
    let drawn = app.interaction_state.pcb_ratsnest.lines().to_vec();
    assert_eq!(drawn.len(), 3, "VCC once, SIG twice");

    let answer = answered(&mut app, &path, &[]);
    let listed = answer["connections"].as_array().expect("a list");
    assert_eq!((answer["count"].as_u64(), listed.len()), (Some(3), 3));
    let origin = held.options.origin;
    let at = |end: &Value| end["at_mm"].clone();
    for (line, row) in drawn.iter().zip(listed) {
        let (from, to) = (
            origin.to_user(line.from.to_mm()),
            origin.to_user(line.to.to_mm()),
        );
        assert_eq!(at(&row["from"]), json!([from.x, from.y]), "{row}");
        assert_eq!(at(&row["to"]), json!([to.x, to.y]), "{row}");
    }
    let vcc = &listed[0];
    assert_eq!(vcc["net"], "VCC");
    assert_eq!(
        vcc["from"],
        json!({"designator": "R1", "pad": "2", "at_mm": [10.0, 69.0]})
    );
    assert_eq!(
        vcc["to"],
        json!({"designator": "R2", "pad": "2", "at_mm": [20.0, 69.0]})
    );
    assert_eq!(vcc["length_mm"], 10.0);
    assert_eq!(listed[1]["to"]["designator"], "R2");
    assert_eq!(listed[2]["to"]["designator"], "C1");
}

#[test]
fn net_narrows_the_list_to_one_net() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(true));
    let sig = answered(&mut app, &path, &["net=sig"]);
    assert_eq!(sig["count"], 2, "{sig}");
    assert!(
        sig["connections"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["net"] == "SIG")
    );
    let vcc = answered(&mut app, &path, &["net=VCC"]);
    assert_eq!(vcc["count"], 1, "{vcc}");
    let gnd = answered(&mut app, &path, &["net=GND"]);
    assert_eq!(gnd["count"], 0, "the routed net lists none: {gnd}");
    match run(&mut app, &path, &["net=NOPE"]) {
        CommandOutcome::Disabled { .. } => {}
        other => panic!("an unknown net must be refused: {other:?}"),
    }
}

#[test]
fn a_fully_routed_board_lists_none() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open_board(&dir, board(false));
    let answer = answered(&mut app, &path, &[]);
    assert_eq!(answer["count"], 0, "{answer}");
    assert_eq!(answer["connections"], json!([]));
}
