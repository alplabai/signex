//! #4141 (docs/DECISIONS.md, 2026-12-20): a route command's answer says
//! what its DRC check covered in `drc_coverage`. A check that did not cover
//! the whole board answers `"drc": null`, keeps what it found under
//! `drc_coverage.partial_findings` and says so in `drc_summary`; a complete
//! one answers as before. A pour whose fill failed is the gap here.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use signex_drc::{DrcRules, ViolationKind};
use signex_drc_dsl::hermetic::check_report_in_memory;
use signex_types::check::CheckReport;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::drc_answer_tests::{
    across, answered, board, landed, made_ids, open, pad, quick_route, route_dispatched, track,
};
use crate::app::command::copper_findings::{self, CheckFailure};
use crate::app::command::failed_pour_fixture::with_failed_pour;

fn coverage(answer: &Value) -> &Value {
    &answer["drc_coverage"]
}

/// The `pass` and `code` of each reason of the answer's coverage.
fn reasons(answer: &Value) -> Vec<(Value, Value)> {
    (coverage(answer)["reasons"]
        .as_array()
        .expect("reasons")
        .iter())
    .map(|reason| (reason["pass"].clone(), reason["code"].clone()))
    .collect()
}

fn pour_gap(pass: &str) -> (Value, Value) {
    (json!(pass), json!("drc-note-pour-not-filled"))
}

/// The headless route across net B's track beside a failed pour: the short
/// it made is found, but the check is incomplete, so `drc` is null and the
/// short is a partial finding.
#[test]
fn a_short_beside_a_failed_pour_is_a_partial_finding() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_failed_pour(board(vec![across()]), false));
    let answer = quick_route(&mut app, &path, &[]);

    assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
    assert_eq!(coverage(&answer)["status"], "incomplete", "{answer}");
    assert_eq!(reasons(&answer), [pour_gap("after")], "{answer}");
    let partial = coverage(&answer)["partial_findings"]
        .as_array()
        .expect("partial findings");
    let short = (partial.iter()).any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(short, "the short is kept: {answer}");
    let summary = answer["drc_summary"].as_str().expect("a summary");
    assert!(summary.contains("is incomplete"), "{summary}");
    assert!(summary.contains("1 finding found so far"), "{summary}");
}

#[test]
fn a_via_beside_a_failed_pour_answers_incomplete() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_failed_pour(board(vec![]), false));
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(20.0, 20.0));
    let operands = [
        format!("document={}", path.display()),
        format!("at={},{}", at.x, at.y),
        "net=B".to_string(),
    ];
    let answer = answered(&mut app, "place_board_via", &operands);

    assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
    assert_eq!(coverage(&answer)["status"], "incomplete", "{answer}");
    assert_eq!(reasons(&answer), [pour_gap("after")], "{answer}");
    assert_eq!(coverage(&answer)["partial_findings"], json!([]), "{answer}");
}

#[test]
fn a_dry_run_beside_a_failed_pour_answers_incomplete_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_failed_pour(board(vec![]), false));
    let before = app.document_state.pcb_board(&path).unwrap().clone();
    let answer = quick_route(&mut app, &path, &["dry_run=true"]);

    assert_eq!(answer["dry_run"], true);
    assert_eq!(coverage(&answer)["status"], "incomplete", "{answer}");
    assert_eq!(reasons(&answer), [pour_gap("after")], "{answer}");
    let after = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(after.segments, before.segments, "nothing landed");
}

/// A pushing route checks the board before it too: both passes miss the
/// pour, so which findings are new is uncertain.
#[test]
fn a_pushing_route_beside_a_failed_pour_names_both_passes() {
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
    let (mut app, path) = open(dir.path(), with_failed_pour(pushed_board, false));
    let operands = [
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
        "mode=shove".to_string(),
    ];
    let answer = answered(&mut app, "place_board_route", &operands);

    let pushed = answer["pushed"].as_array().expect("pushed");
    assert!(
        pushed.contains(&json!(Uuid::from_u128(11).to_string())),
        "{answer}"
    );
    assert_eq!(coverage(&answer)["passes"], json!(["after", "before"]));
    assert_eq!(coverage(&answer)["novelty"], "uncertain", "{answer}");
    assert_eq!(
        reasons(&answer),
        [pour_gap("after"), pour_gap("before")],
        "{answer}"
    );
    assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
    let summary = answer["drc_summary"].as_str().expect("a summary");
    assert!(summary.contains("which are new is uncertain"), "{summary}");
}

/// A caution (a rule that lowers a clearance) is no gap: the answer is the
/// complete one, `drc_summary` as before.
#[test]
fn a_caution_only_check_answers_as_before() {
    let caution = "DRC: rule tight lowers the clearance";
    let report = CheckReport::new(
        "drc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![caution.into()],
    )
    .with_cautions(vec![caution.into()]);
    let items = BTreeSet::from(["t1".to_string()]);
    let checked = signex_drc::edit_findings::edit_check(Some(&report), &report, &items);
    let mut answer = json!({});
    copper_findings::answer_drc(&mut answer, &Ok(checked));

    let expected = json!({"drc": [], "drc_summary": "DRC: no new finding on the new copper"});
    assert_eq!(answer, expected, "complete, the shape of before #4141");
}

/// The check after the route ran, the one before it failed: the after
/// pass's short is kept as a partial finding, its novelty uncertain, and
/// the failure is the before pass's reason.
#[test]
fn a_failed_check_before_keeps_the_after_findings_as_partial() {
    let crossing = vec![
        track(21, (20.0, -3.0), (20.0, 3.0), 2),
        track(22, (17.0, 0.0), (23.0, 0.0), 3),
    ];
    let board: PcbBoard = serde_json::from_value(board(crossing)).unwrap();
    let rules = DrcRules::for_board(&board, &[]).expect("rules");
    let en_us = signex_i18n::I18n::en_us();
    let after = check_report_in_memory(
        &board,
        &rules,
        "/b/board.snxpcb",
        &*en_us,
        &signex_drc::OneWorker,
    )
    .expect("the after pass");
    let copper = BTreeSet::from([Uuid::from_u128(21).to_string()]);
    let failed = CheckFailure::new(CheckFailure::CHECK_FAILED, "the before check failed");
    let checked = copper_findings::edit_findings_of(&after, Some(Err(failed)), &copper);
    let mut answer = json!({});
    copper_findings::answer_drc(&mut answer, &Ok(checked));

    assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
    assert_eq!(coverage(&answer)["status"], "incomplete", "{answer}");
    assert_eq!(coverage(&answer)["novelty"], "uncertain", "{answer}");
    assert_eq!(
        reasons(&answer),
        [(json!("before"), json!("check_failed"))],
        "{answer}"
    );
    let partial = coverage(&answer)["partial_findings"]
        .as_array()
        .expect("partial findings");
    let short = (partial.iter()).any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(short, "the after pass's short is kept: {answer}");
}

/// #4141 (Hakan, 2026-12-21): a route that pushed nothing runs no check
/// before it, and its novelty is `certain`, only because every piece of
/// copper it made has an id the board did not have, so no earlier finding
/// can name it. This pins that identity invariant.
#[test]
fn a_route_that_pushes_nothing_makes_only_fresh_ids() {
    let existing = track(77, (0.0, 5.0), (10.0, 5.0), 2);
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_failed_pour(board(vec![existing]), false));
    let before = app.document_state.pcb_board(&path).unwrap();
    let had: BTreeSet<String> = (before.segments.iter().map(|t| t.uuid))
        .chain(before.vias.iter().map(|v| v.uuid))
        .chain(before.free.arcs.iter().map(|a| a.uuid))
        .map(|id| id.to_string())
        .collect();
    let answer = quick_route(&mut app, &path, &[]);

    let made = made_ids(&answer);
    assert!(!made.is_empty(), "the route made copper: {answer}");
    assert!(made.iter().all(|id| !had.contains(id)), "{made:?} {had:?}");
    assert_eq!(coverage(&answer)["passes"], json!(["after"]), "{answer}");
    assert_eq!(coverage(&answer)["novelty"], "certain", "{answer}");
}

/// The Messages lines this test's thread logged in `lines` that say a
/// check is incomplete. Read from a `Capture`, not the shared ring, so a
/// test running beside it on another thread adds none (#4130).
fn incomplete_lines(lines: &[crate::diagnostics::DiagnosticEntry]) -> usize {
    (lines.iter())
        .filter(|line| line.message.contains("is incomplete"))
        .count()
}

/// A headless route beside a failed pour: its run's Messages carry the
/// incomplete WARN line exactly once.
#[test]
fn a_headless_route_beside_a_failed_pour_says_incomplete_once() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_failed_pour(board(vec![]), false));
    let capture = crate::diagnostics::Capture::begin();
    let answer = quick_route(&mut app, &path, &[]);

    assert_eq!(coverage(&answer)["status"], "incomplete", "{answer}");
    assert_eq!(incomplete_lines(&capture.finish()), 1);
}

/// The same route undone before its check lands, settled as a headless run
/// settles its ticket (a headless run settles at once, so this is the
/// operand path it runs, with the undo in between): stale, and nothing
/// said about coverage.
#[test]
fn a_stale_headless_route_beside_a_failed_pour_says_nothing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), with_failed_pour(board(vec![]), false));
    let capture = crate::diagnostics::Capture::begin();
    let (ticket, task) = route_dispatched(&mut app, &path);
    let undone = app.document_state.undo_board(&path).expect("undoes");
    assert!(undone, "the route is taken back");
    let answer = landed(&mut app, ticket, task);

    assert_eq!(coverage(&answer)["status"], "stale", "{answer}");
    assert_eq!(incomplete_lines(&capture.finish()), 0);
}

/// #4141 (Hakan, 2026-12-21): a board that sets no clearance, or sets it
/// to 0, is checked at the default clearance, which DRC notes as an
/// incomplete check, as Validate counts it: an assumed constraint stays
/// visible to the caller, so the route answers incomplete.
#[test]
fn a_route_on_a_board_without_a_set_clearance_is_incomplete() {
    let unset = json!({"grid_size": 0.5, "trace_width": 0.25});
    let zero = json!({"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.0});
    for setup in [unset, zero] {
        let mut value = board(vec![]);
        value["setup"] = setup.clone();
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open(dir.path(), value);
        let answer = quick_route(&mut app, &path, &[]);

        assert_eq!(answer.get("drc"), Some(&Value::Null), "{setup}: {answer}");
        assert_eq!(coverage(&answer)["status"], "incomplete", "{setup}");
        let default = (json!("after"), json!("drc-note-default-clearance"));
        assert_eq!(reasons(&answer), [default], "{setup}: {answer}");
    }
}
