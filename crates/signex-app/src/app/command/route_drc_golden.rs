//! The answers of route, via, dry run, pushing route and dragging move
//! commands whose DRC check is complete, run headless, each with its fresh
//! ids, its temporary path and its finding keys named by placeholders, so
//! the same commands give the same text in every run (#4141).

use serde_json::{Value, json};
use signex_types::pcb::Point;
use uuid::Uuid;

use super::drc_answer_tests::{across, answered, board, open, pad, quick_route, track};

/// `answer` as text with its document, the ids of its new copper and its
/// findings' keys named by placeholders.
/// Reads only with `get`, so no field the answer lacks is added. A fixture
/// id starts with `00000000-`; any other id is fresh.
fn normalized(mut answer: Value) -> String {
    answer["document"] = json!("<document>");
    let listed = |key: &str| answer.get(key).and_then(Value::as_array).cloned();
    let made: Vec<String> = ["tracks", "vias", "dragged"]
        .into_iter()
        .filter_map(listed)
        .flatten()
        .filter_map(|item| item.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.starts_with("00000000-"))
        .collect();
    let findings = answer.get_mut("drc").and_then(Value::as_array_mut);
    for finding in findings.into_iter().flatten() {
        finding["key"] = json!("<key>");
        finding["evidence"]["waiver_key"] = json!("<key>");
        finding["sheet"] = json!("<document>");
    }
    let mut text = answer.to_string();
    for (n, id) in made.iter().enumerate() {
        text = text.replace(id.as_str(), &format!("<id{n}>"));
    }
    text
}

fn via_at(x: f64, y: f64, net: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![]));
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(x, y));
    let operands = [
        format!("document={}", path.display()),
        format!("at={},{}", at.x, at.y),
        format!("net={net}"),
    ];
    answered(&mut app, "place_board_via", &operands)
}

fn route_on(board: Value, extra: &[&str]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board);
    quick_route(&mut app, &path, extra)
}

fn shove() -> Value {
    let mut pushed_board = board(vec![
        track(11, (2.0, 0.3), (8.0, 0.3), 2),
        track(12, (2.0, 0.3), (2.0, 5.0), 2),
        track(13, (8.0, 5.0), (8.0, 0.3), 2),
    ]);
    let net_b = [pad(3, 2.0, 5.0, (2, "B")), pad(4, 8.0, 5.0, (2, "B"))];
    pushed_board["footprints"]
        .as_array_mut()
        .unwrap()
        .extend(net_b);
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), pushed_board);
    let operands = [
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
        "mode=shove".to_string(),
    ];
    answered(&mut app, "place_board_route", &operands)
}

/// R1 at (10, 10) with its net A pad at (11, 10) and net A's track from
/// (20, 10) onto it, and net B's track across where R1 moves to.
fn drag() -> Value {
    let r1 = Uuid::from_u128(7);
    let value = json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}, {"number": 2, "name": "B"}],
        "footprints": [{
            "uuid": r1, "reference": "R1", "position": {"x": 10.0, "y": 10.0},
            "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(112), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 0.5},
                "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
            }]
        }],
        "segments": [
            track(900, (20.0, 10.0), (11.0, 10.0), 1),
            track(901, (15.0, 0.0), (15.0, 9.0), 2)
        ]
    });
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), value);
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(10.0, 4.0));
    let operands = [
        format!("document={}", path.display()),
        format!("id={r1}"),
        format!("at={},{}", at.x, at.y),
    ];
    answered(&mut app, "set_footprint_position", &operands)
}

/// Each complete answer, by name, normalized.
fn complete_answers() -> Vec<(&'static str, String)> {
    vec![
        ("route_clean", normalized(route_on(board(vec![]), &[]))),
        (
            "route_short",
            normalized(route_on(board(vec![across()]), &[])),
        ),
        (
            "dry_run",
            normalized(route_on(board(vec![across()]), &["dry_run=true"])),
        ),
        ("via_clear", normalized(via_at(5.0, 5.0, "B"))),
        ("via_short", normalized(via_at(0.0, 0.0, "B"))),
        ("shove", normalized(shove())),
        ("drag", normalized(drag())),
    ]
}

/// The complete answers as `b9f5e9e8b`, before #4141, gave them: captured
/// from the same commands run on b9f5e9e8b. `joined_pads` alone differs from
/// that capture: since #4106 it lists the route's own-net pads too.
const BEFORE_4141: [(&str, &str); 7] = [
    (
        "route_clean",
        r#"{"document":"<document>","drc":[],"drc_summary":"DRC: no new finding on the new copper","dry_run":false,"glossed":[],"glossed_away":[],"joined_pads":[{"net":"A","pad":"P1.1"},{"net":"A","pad":"P2.1"}],"layer":"TopCopper","nets":["A"],"pushed":[],"removed":[],"revision":2,"tracks":[{"end":[10.0,0.0],"id":"<id0>","layer":"TopCopper","net":"A","start":[0.0,0.0],"width_mm":0.25}],"vias":[],"width_mm":0.25}"#,
    ),
    (
        "route_short",
        r#"{"document":"<document>","drc":[{"evidence":{"at":[5.0,0.0],"layers":["TopCopper"],"measured_nm":0,"nets":["B","A"],"required_nm":200000,"waiver_key":"<key>"},"items":["00000000-0000-0000-0000-00000000000b","<id0>"],"key":"<key>","message":"short, B / A","rule":"builtin::short","severity":"error","sheet":"<document>"}],"drc_summary":"DRC: 1 new finding on the new copper, listed in `drc`","dry_run":false,"glossed":[],"glossed_away":[],"joined_pads":[{"net":"A","pad":"P1.1"},{"net":"A","pad":"P2.1"}],"layer":"TopCopper","nets":["A"],"pushed":[],"removed":[],"revision":2,"tracks":[{"end":[10.0,0.0],"id":"<id0>","layer":"TopCopper","net":"A","start":[0.0,0.0],"width_mm":0.25}],"vias":[],"width_mm":0.25}"#,
    ),
    (
        "dry_run",
        r#"{"document":"<document>","drc":[{"evidence":{"at":[5.0,0.0],"layers":["TopCopper"],"measured_nm":0,"nets":["B","A"],"required_nm":200000,"waiver_key":"<key>"},"items":["00000000-0000-0000-0000-00000000000b","<id0>"],"key":"<key>","message":"short, B / A","rule":"builtin::short","severity":"error","sheet":"<document>"}],"drc_summary":"DRC: 1 new finding on the new copper, listed in `drc`","dry_run":true,"glossed":[],"glossed_away":[],"joined_pads":[{"net":"A","pad":"P1.1"},{"net":"A","pad":"P2.1"}],"layer":"TopCopper","nets":["A"],"pushed":[],"removed":[],"revision":1,"tracks":[{"end":[10.0,0.0],"id":"<id0>","layer":"TopCopper","net":"A","start":[0.0,0.0],"width_mm":0.25}],"vias":[],"width_mm":0.25}"#,
    ),
    (
        "via_clear",
        r#"{"document":"<document>","drc":[],"drc_summary":"DRC: no new finding on the new copper","dry_run":false,"revision":2,"vias":[{"at":[5.0,-5.0],"diameter_mm":0.6,"drill_mm":0.3,"id":"<id0>","layers":["TopCopper","BottomCopper"],"net":"B","via_type":"through"}]}"#,
    ),
    (
        "via_short",
        r#"{"document":"<document>","drc":[{"evidence":{"at":[0.0,0.0],"layers":["TopCopper"],"measured_nm":0,"nets":["A","B"],"required_nm":200000,"waiver_key":"<key>"},"items":["00000000-0000-0000-0000-000000000101/00000000-0000-0000-0000-000000000201","<id0>"],"key":"<key>","message":"short, A / B","rule":"builtin::short","severity":"error","sheet":"<document>"}],"drc_summary":"DRC: 1 new finding on the new copper, listed in `drc`","dry_run":false,"revision":2,"vias":[{"at":[0.0,0.0],"diameter_mm":0.6,"drill_mm":0.3,"id":"<id0>","layers":["TopCopper","BottomCopper"],"net":"B","via_type":"through"}]}"#,
    ),
    (
        "shove",
        r#"{"document":"<document>","drc":[],"drc_summary":"DRC: no new finding on the new copper","dry_run":false,"glossed":[],"glossed_away":[],"joined_pads":[{"net":"A","pad":"P1.1"},{"net":"A","pad":"P2.1"}],"layer":"TopCopper","nets":["A"],"pushed":["00000000-0000-0000-0000-00000000000b","00000000-0000-0000-0000-00000000000c","00000000-0000-0000-0000-00000000000d"],"removed":[],"revision":2,"tracks":[{"end":[10.0,0.0],"id":"<id0>","layer":"TopCopper","net":"A","start":[0.0,0.0],"width_mm":0.25}],"vias":[],"width_mm":0.25}"#,
    ),
    (
        "drag",
        r#"{"changed":true,"designator":"R1","document":"<document>","dragged":[{"id":"00000000-0000-0000-0000-000000000384","net":"A"},{"id":"<id0>","net":"A"}],"id":"00000000-0000-0000-0000-000000000007","position":{"x":10.0,"y":-4.0},"rotation":0.0,"side":"top"}"#,
    ),
];

/// #4141: a complete check answers byte for byte as before, with no
/// `drc_coverage`, for every answer kind.
#[test]
fn complete_answers_keep_their_shape_from_before_4141() {
    let now = complete_answers();
    assert_eq!(now.len(), BEFORE_4141.len());
    for ((name, text), (before_name, before)) in now.iter().zip(BEFORE_4141) {
        assert_eq!(*name, before_name);
        assert_eq!(text, before, "{name}");
    }
}
