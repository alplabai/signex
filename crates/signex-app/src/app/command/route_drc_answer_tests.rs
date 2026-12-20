//! P5 (docs/DECISIONS.md, 2026-12-20): a route command's answer lists the
//! DRC findings its own copper made, in `check_drc`'s shape, and says in
//! one line when there are none; a finding the board had before the route
//! is not listed.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_drc::ViolationKind;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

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

fn track(n: u128, a: (f64, f64), b: (f64, f64), net: u32) -> Value {
    json!({
        "uuid": Uuid::from_u128(n), "start": {"x": a.0, "y": a.1}, "end": {"x": b.0, "y": b.1},
        "width": 0.25, "layer": "TopCopper", "net": net
    })
}

/// Net A's pads P1 at (0, 0) and P2 at (10, 0), and the tracks `segments`
/// of nets B and C; 0.25 mm tracks and a 0.2 mm clearance.
fn board(segments: Vec<Value>) -> Value {
    json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [
            {"number": 1, "name": "A"}, {"number": 2, "name": "B"}, {"number": 3, "name": "C"}
        ],
        "footprints": [pad(1, 0.0, 0.0, (1, "A")), pad(2, 10.0, 0.0, (1, "A"))],
        "segments": segments
    })
}

/// Net B's track across the straight way from P1 to P2.
fn across() -> Value {
    track(11, (5.0, -3.0), (5.0, 3.0), 2)
}

/// `board` open in its tab, listed as the project's board.
fn open(dir: &Path, board: Value) -> (Signex, PathBuf) {
    let board: PcbBoard = serde_json::from_value(board).unwrap();
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn answered(app: &mut Signex, id: &str, operands: &[String]) -> Value {
    let command = AppCommandId::new(id).unwrap();
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn quick_route(app: &mut Signex, path: &Path, extra: &[&str]) -> Value {
    let mut operands = vec![
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
    ];
    operands.extend(extra.iter().map(|operand| operand.to_string()));
    answered(app, "place_board_quick_route", &operands)
}

/// The ids of the tracks and vias the answer says the route made.
fn made_ids(answer: &Value) -> Vec<String> {
    let listed = |key: &str| answer[key].as_array().cloned().unwrap_or_default();
    (listed("tracks").into_iter().chain(listed("vias")))
        .map(|item| item["id"].as_str().expect("an id").to_string())
        .collect()
}

fn findings(answer: &Value) -> &Vec<Value> {
    answer["drc"].as_array().expect("drc is a list")
}

#[test]
fn a_route_that_crosses_another_net_lists_the_short_its_copper_made() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![across()]));
    let answer = quick_route(&mut app, &path, &[]);

    let made = made_ids(&answer);
    let found = findings(&answer);
    let short = (found.iter())
        .find(|f| f["rule"] == ViolationKind::Short.rule_id())
        .unwrap_or_else(|| panic!("a short is listed: {answer}"));
    let items: Vec<&str> = (short["items"].as_array().unwrap().iter())
        .filter_map(Value::as_str)
        .collect();
    assert!(items.contains(&Uuid::from_u128(11).to_string().as_str()), "{short}");
    assert!(items.iter().any(|item| made.iter().any(|id| id == item)), "{short}");
    for finding in found {
        for field in [
            "rule", "severity", "message", "evidence", "items", "sheet", "key",
        ] {
            assert!(finding.get(field).is_some(), "check_drc's {field}: {finding}");
        }
    }
    let summary = answer["drc_summary"].as_str().expect("a summary line");
    assert!(summary.contains("new finding"), "{summary}");
}

#[test]
fn a_clean_route_says_there_is_no_new_finding() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![]));
    let answer = quick_route(&mut app, &path, &[]);

    assert!(!made_ids(&answer).is_empty(), "the route made copper: {answer}");
    assert_eq!(answer["drc"], json!([]), "{answer}");
    assert_eq!(answer["drc_summary"], "DRC: no new finding on the new copper");
}

#[test]
fn a_finding_the_board_had_before_the_route_is_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    // Nets B and C already cross, away from the route.
    let old_short = vec![
        track(21, (20.0, -3.0), (20.0, 3.0), 2),
        track(22, (17.0, 0.0), (23.0, 0.0), 3),
    ];
    let (mut app, path) = open(dir.path(), board(old_short));
    let before = {
        let board = app.document_state.pcb_board(&path).unwrap();
        let (rules, _) = app.board_design_rules(&path, board).expect("rules");
        signex_drc::run(board, &rules).count(ViolationKind::Short)
    };
    assert!(before > 0, "the board has the B / C short");

    let answer = quick_route(&mut app, &path, &[]);
    assert_eq!(answer["drc"], json!([]), "{answer}");
    assert_eq!(answer["drc_summary"], "DRC: no new finding on the new copper");
}

#[test]
fn a_dry_run_lists_what_its_route_would_make_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![across()]));
    let before = app.document_state.pcb_board(&path).unwrap().clone();
    let answer = quick_route(&mut app, &path, &["dry_run=true"]);

    assert_eq!(answer["dry_run"], true);
    let short = findings(&answer).iter().any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(short, "the short the route would make: {answer}");
    let after = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(after.segments, before.segments, "nothing landed");
}

#[test]
fn a_via_of_another_net_on_a_pad_lists_its_short() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![]));
    let operands = [
        format!("document={}", path.display()),
        "at=P1.1".to_string(),
        "net=B".to_string(),
    ];
    let answer = answered(&mut app, "place_board_via", &operands);

    let via = answer["vias"][0]["id"].as_str().expect("the via").to_string();
    let found = findings(&answer);
    let short = found.iter().any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(short, "the via's short with P1: {answer}");
    for finding in found {
        let items = finding["items"].as_array().unwrap();
        assert!(items.iter().any(|item| item == via.as_str()), "{finding}");
    }
}

#[test]
fn a_via_clear_of_other_nets_lists_no_short() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![]));
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(5.0, 5.0));
    let operands = [
        format!("document={}", path.display()),
        format!("at={},{}", at.x, at.y),
        "net=B".to_string(),
    ];
    let answer = answered(&mut app, "place_board_via", &operands);

    let short = findings(&answer).iter().any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(!short, "{answer}");
    assert!(answer["drc_summary"].as_str().is_some(), "{answer}");
}
