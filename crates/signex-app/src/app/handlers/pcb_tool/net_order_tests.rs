//! #4118 — `route_net` routes every unrouted connection of a net in one
//! command: the shortest first, as Interactive Routing routes one, one undo
//! step; a connection it cannot route is listed with the reason while the
//! rest are routed; a dry run places nothing and answers the same plan; a
//! routed net has nothing to route; a pour's connections are left to it,
//! and a pour whose fill failed keeps the net from reading fully routed.

use std::path::Path;

use serde_json::{Value, json};
use signex_types::pcb::Point;
use uuid::Uuid;

use super::route_order_tests::{
    answered, assert_legal, document, headless, open, pad, refusal, track,
};
use super::tests::{board_of, live, undo};
use crate::app::Signex;
use crate::app::command::failed_pour_fixture::{POUR, with_failed_pour};

/// Net A's pads P1 (0, 0), P2 (4, 0), P3 (4, 6) and P4 (12, 6): the
/// ratsnest joins them P1-P2 (4 mm), P2-P3 (6 mm), P3-P4 (8 mm). Net B
/// holds the `segments`; 0.25 mm tracks and a 0.2 mm clearance.
fn four_pads(segments: Vec<Value>) -> Value {
    json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}, {"number": 2, "name": "B"}],
        "footprints": [
            pad(1, 0.0, 0.0, (1, "A")),
            pad(2, 4.0, 0.0, (1, "A")),
            pad(3, 4.0, 6.0, (1, "A")),
            pad(4, 12.0, 6.0, (1, "A")),
        ],
        "segments": segments
    })
}

/// Net B's closed square around P4, (10, 4)..(14, 8): no route reaches P4.
fn walled_p4() -> Vec<Value> {
    let corners = [(10.0, 4.0), (14.0, 4.0), (14.0, 8.0), (10.0, 8.0)];
    (0..4)
        .map(|i| track(31 + i as u128, corners[i], corners[(i + 1) % 4], 2))
        .collect()
}

/// The revision of the board's engine, which a route command answers.
fn engine_revision(app: &Signex, path: &Path) -> u64 {
    (app.document_state.board_engine(path))
        .expect("an open board")
        .revision()
}

fn route_net(app: &mut Signex, path: &Path, extra: &[&str]) -> Value {
    answered(headless(app, "route_net", &operands(path, extra)))
}

fn operands(path: &Path, extra: &[&str]) -> Vec<String> {
    let mut all = vec![document(path), "net=A".to_string()];
    all.extend(extra.iter().map(|operand| operand.to_string()));
    all
}

fn list<'a>(answer: &'a Value, key: &str) -> &'a Vec<Value> {
    (answer[key].as_array()).unwrap_or_else(|| panic!("{key} is a list: {answer}"))
}

/// The pads each listed connection joins, in the order listed.
fn ends(rows: &[Value]) -> Vec<(String, String)> {
    (rows.iter())
        .map(|row| {
            let pad = |key: &str| row[key].as_str().expect("a pad").to_string();
            (pad("from"), pad("to"))
        })
        .collect()
}

fn pads(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    (pairs.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Each routed connection as a plan reads it: its pads, length, layers and
/// how many vias, no ids.
fn plan(answer: &Value) -> Vec<Value> {
    (list(answer, "routed").iter())
        .map(|row| {
            json!([
                row["from"],
                row["to"],
                row["length_mm"],
                row["layers"],
                row["vias"].as_array().map(Vec::len),
            ])
        })
        .collect()
}

#[test]
fn a_four_pad_net_routes_all_three_connections_in_one_call_and_one_undo_takes_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), four_pads(Vec::new()));
    let before = live(&app, &path);

    let answer = route_net(&mut app, &path, &[]);

    let shortest_first = pads(&[("P1.1", "P2.1"), ("P2.1", "P3.1"), ("P3.1", "P4.1")]);
    assert_eq!(ends(list(&answer, "routed")), shortest_first, "{answer}");
    assert!(list(&answer, "not_routed").is_empty(), "{answer}");
    assert_eq!(answer["net"], "A");
    assert_eq!(answer["dry_run"], false);
    assert_eq!(
        answer["connections"],
        json!({"total": 3, "routed": 3, "unrouted": 0}),
        "{answer}"
    );
    assert_eq!(answer["unrouted_before"], 3);
    let origin = board_of(&app, &path).options.origin;
    let p4 = origin.to_user(Point::new(12.0, 6.0));
    assert_eq!(list(&answer, "routed")[2]["to_at_mm"], json!([p4.x, p4.y]));
    assert_eq!(answer["fully_routed"], true);
    assert_eq!(answer["coverage_complete"], true);
    for row in list(&answer, "routed") {
        assert!(row["length_mm"].as_f64().is_some_and(|l| l > 0.0), "{row}");
        assert_eq!(row["layers"], json!(["TopCopper"]), "{row}");
        for id in list(row, "tracks") {
            let id = Uuid::parse_str(id.as_str().unwrap()).unwrap();
            let board = board_of(&app, &path);
            assert!(board.segments.iter().any(|s| s.uuid == id), "{row}");
        }
    }
    assert_legal(&app, &path);
    let ratsnest = pcb_geom::ratsnest(board_of(&app, &path));
    assert!(ratsnest.is_empty(), "the net is joined: {ratsnest:?}");

    undo(&mut app);
    assert_eq!(live(&app, &path), before, "one undo takes every route back");
}

#[test]
fn a_blocked_connection_is_listed_with_its_reason_and_the_rest_are_routed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), four_pads(walled_p4()));
    let before = live(&app, &path);

    let answer = route_net(&mut app, &path, &[]);

    let routed = pads(&[("P1.1", "P2.1"), ("P2.1", "P3.1")]);
    assert_eq!(ends(list(&answer, "routed")), routed, "{answer}");
    let not_routed = list(&answer, "not_routed");
    assert_eq!(ends(not_routed), pads(&[("P3.1", "P4.1")]), "{answer}");
    let reason = not_routed[0]["reason"].as_str().expect("a reason");
    assert!(!reason.trim().is_empty(), "{answer}");
    assert_eq!(
        answer["connections"],
        json!({"total": 3, "routed": 2, "unrouted": 1}),
        "{answer}"
    );
    assert_eq!(answer["fully_routed"], false);
    assert_ne!(live(&app, &path), before, "the routed two landed");
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "as one undo step");
}

#[test]
fn a_net_none_of_whose_connections_routes_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut board = four_pads(walled_p4());
    // Only P3 and P4 are on net A: its one connection is walled off.
    for n in [0, 1] {
        board["footprints"][n]["pads"][0]["net"] = json!({"number": 2, "name": "B"});
    }
    let (mut app, path) = open(dir.path(), board);
    let before = live(&app, &path);

    let why = refusal(headless(&mut app, "route_net", &operands(&path, &[])));

    assert!(!why.trim().is_empty());
    assert_eq!(live(&app, &path), before, "nothing landed");
}

#[test]
fn a_dry_run_places_nothing_and_answers_the_same_plan() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), four_pads(walled_p4()));
    let before = live(&app, &path);
    let revision = engine_revision(&app, &path);

    let dry = route_net(&mut app, &path, &["dry_run=true"]);

    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["revision"], json!(revision), "{dry}");
    assert_eq!(live(&app, &path), before, "nothing landed");
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "and no undo step was made");
    let real = route_net(&mut app, &path, &[]);
    assert_eq!(plan(&dry), plan(&real), "{dry}\n{real}");
    assert_eq!(
        ends(list(&dry, "not_routed")),
        ends(list(&real, "not_routed"))
    );
    assert_eq!(dry["connections"], real["connections"]);
}

#[test]
fn a_net_already_routed_answers_with_nothing_to_route() {
    let dir = tempfile::tempdir().unwrap();
    let joined = vec![
        track(41, (0.0, 0.0), (4.0, 0.0), 1),
        track(42, (4.0, 0.0), (4.0, 6.0), 1),
        track(43, (4.0, 6.0), (12.0, 6.0), 1),
    ];
    let (mut app, path) = open(dir.path(), four_pads(joined));
    let before = live(&app, &path);
    let revision = engine_revision(&app, &path);

    let answer = route_net(&mut app, &path, &[]);

    assert_eq!(answer["nothing_to_route"], true, "{answer}");
    assert!(list(&answer, "routed").is_empty(), "{answer}");
    assert!(list(&answer, "not_routed").is_empty(), "{answer}");
    assert_eq!(
        answer["connections"],
        json!({"total": 3, "routed": 3, "unrouted": 0}),
        "{answer}"
    );
    assert_eq!(answer["fully_routed"], true);
    assert_eq!(answer["revision"], json!(revision));
    assert_eq!(live(&app, &path), before, "nothing changed");
}

/// A net-A pour over P1, P2 and P3, (-2, -2)..(6, 8); P4 is outside it.
fn with_pour(mut board: Value) -> Value {
    let outline = [(-2.0, -2.0), (6.0, -2.0), (6.0, 8.0), (-2.0, 8.0)];
    board["zones"] = json!([{
        "uuid": Uuid::from_u128(4002), "net": 1, "layer": "TopCopper",
        "fill_type": "pour", "clearance": 0.3,
        "outline": outline.map(|(x, y)| json!({"x": x, "y": y})),
    }]);
    board
}

#[test]
fn a_net_with_a_pour_routes_only_what_the_pour_does_not_connect() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_pour(four_pads(Vec::new())));

    let answer = route_net(&mut app, &path, &[]);

    assert_eq!(
        ends(list(&answer, "routed")),
        pads(&[("P3.1", "P4.1")]),
        "the pour joins P1, P2 and P3: {answer}"
    );
    assert_eq!(answer["unrouted_before"], 1, "{answer}");
    assert_eq!(answer["connections"]["unrouted"], 0, "{answer}");
    assert_eq!(answer["coverage_complete"], true);
}

#[test]
fn a_pour_whose_fill_failed_connects_nothing_and_the_net_is_not_fully_routed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_failed_pour(four_pads(Vec::new()), false));

    let answer = route_net(&mut app, &path, &[]);

    // The pour connects nothing, so every connection is routed by track.
    assert_eq!(list(&answer, "routed").len(), 3, "{answer}");
    assert_eq!(answer["connections"]["unrouted"], 0, "{answer}");
    assert_eq!(answer["coverage_complete"], false, "{answer}");
    let failed = list(&answer, "failed_pours");
    assert_eq!(failed.len(), 1, "{answer}");
    assert_eq!(failed[0]["zone"], json!(POUR.to_string()), "{answer}");
    assert_eq!(answer["fully_routed"], false, "{answer}");
}
