//! #4106: a route's `joined_pads` lists every pad its copper lands on, of
//! its own net as well as of no net, and is empty only when no end touches
//! a pad.

use serde_json::Value;

use super::drc_answer_tests::{answered, board, open};

fn pads(answer: &Value) -> Vec<(String, Value)> {
    (answer["joined_pads"].as_array())
        .unwrap_or_else(|| panic!("joined_pads is a list: {answer}"))
        .iter()
        .map(|pad| {
            (
                pad["pad"].as_str().expect("a pad").to_string(),
                pad["net"].clone(),
            )
        })
        .collect()
}

fn track(operands: &[&str]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(Vec::new()));
    let mut all = vec![format!("document={}", path.display())];
    all.extend(operands.iter().map(|operand| operand.to_string()));
    answered(&mut app, "place_board_track", &all)
}

#[test]
fn a_track_from_pad_to_pad_lists_both_pads() {
    let answer = track(&["start=P1.1", "end=P2.1"]);
    let net = Value::from("A");
    assert_eq!(
        pads(&answer),
        [("P1.1".to_string(), net.clone()), ("P2.1".to_string(), net)],
        "{answer}"
    );
}

#[test]
fn a_dry_run_track_from_pad_to_pad_lists_both_pads() {
    let answer = track(&["start=P1.1", "end=P2.1", "dry_run=true"]);
    let listed: Vec<String> = pads(&answer).into_iter().map(|(pad, _)| pad).collect();
    assert_eq!(listed, ["P1.1", "P2.1"], "{answer}");
}

#[test]
fn a_track_from_a_pad_to_bare_board_lists_only_that_pad() {
    let answer = track(&["start=P1.1", "end=5,5", "net=A"]);
    let listed: Vec<String> = pads(&answer).into_iter().map(|(pad, _)| pad).collect();
    assert_eq!(listed, ["P1.1"], "{answer}");
}

#[test]
fn a_track_on_bare_board_lists_no_pad() {
    // No copper is under the start, so the route names its layer (#2981).
    let answer = track(&["start=3,5", "end=7,5", "net=A", "layer=TopCopper"]);
    assert!(pads(&answer).is_empty(), "{answer}");
}
