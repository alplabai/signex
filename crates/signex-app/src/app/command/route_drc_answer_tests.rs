//! docs/DECISIONS.md, 2026-12-20: a route command's answer lists the DRC
//! findings its own copper made, in `check_drc`'s shape, and says in one
//! line when there are none; a finding the board had before the route is
//! not listed, nor an old finding of a track it pushed; a check that cannot
//! run answers `null` with the reason.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_drc::{DrcRules, ViolationKind};
use signex_engine::pcb::route::RouteDraft;
use signex_types::pcb::{PcbBoard, Point, Segment};
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use crate::app::command::copper_findings;
use crate::app::command::failed_pour_fixture::{POUR, with_failed_pour};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::commands::board_route::order::RouteMade;
use crate::app::state::commands::board_route::plan::route_copper;
use crate::app::state::commands::board_then_check::checked_board;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// A footprint `P<n>` holding one round 1 mm top pad at (`x`, `y`).
pub(super) fn pad(n: u128, x: f64, y: f64, net: (u32, &str)) -> Value {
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

pub(super) fn track(n: u128, a: (f64, f64), b: (f64, f64), net: u32) -> Value {
    json!({
        "uuid": Uuid::from_u128(n), "start": {"x": a.0, "y": a.1}, "end": {"x": b.0, "y": b.1},
        "width": 0.25, "layer": "TopCopper", "net": net
    })
}

/// Net A's pads P1 at (0, 0) and P2 at (10, 0), and the tracks `segments`
/// of nets B and C; 0.25 mm tracks and a 0.2 mm clearance.
pub(super) fn board(segments: Vec<Value>) -> Value {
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
pub(super) fn across() -> Value {
    track(11, (5.0, -3.0), (5.0, 3.0), 2)
}

/// `board` open in its tab, listed as the project's board.
pub(super) fn open(dir: &Path, board: Value) -> (Signex, PathBuf) {
    let board: PcbBoard = serde_json::from_value(board).unwrap();
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

pub(super) fn answered(app: &mut Signex, id: &str, operands: &[String]) -> Value {
    let command = AppCommandId::new(id).unwrap();
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

pub(super) fn quick_route(app: &mut Signex, path: &Path, extra: &[&str]) -> Value {
    let mut operands = vec![
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "end=P2.1".to_string(),
    ];
    operands.extend(extra.iter().map(|operand| operand.to_string()));
    answered(app, "place_board_quick_route", &operands)
}

/// The ids of the tracks and vias the answer says the route made.
pub(super) fn made_ids(answer: &Value) -> Vec<String> {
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
    assert!(
        items.contains(&Uuid::from_u128(11).to_string().as_str()),
        "{short}"
    );
    assert!(
        items.iter().any(|item| made.iter().any(|id| id == item)),
        "{short}"
    );
    for finding in found {
        for field in [
            "rule", "severity", "message", "evidence", "items", "sheet", "key",
        ] {
            assert!(
                finding.get(field).is_some(),
                "check_drc's {field}: {finding}"
            );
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

    assert!(
        !made_ids(&answer).is_empty(),
        "the route made copper: {answer}"
    );
    assert_eq!(answer["drc"], json!([]), "{answer}");
    assert_eq!(
        answer["drc_summary"],
        "DRC: no new finding on the new copper"
    );
    // #4141: a complete check keeps the answer's shape, no `drc_coverage`.
    assert!(answer.get("drc_coverage").is_none(), "{answer}");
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
    assert_eq!(
        answer["drc_summary"],
        "DRC: no new finding on the new copper"
    );
}

#[test]
fn a_dry_run_lists_what_its_route_would_make_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![across()]));
    let before = app.document_state.pcb_board(&path).unwrap().clone();
    let answer = quick_route(&mut app, &path, &["dry_run=true"]);

    assert_eq!(answer["dry_run"], true);
    let short = findings(&answer)
        .iter()
        .any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(short, "the short the route would make: {answer}");
    let after = app.document_state.pcb_board(&path).unwrap();
    assert_eq!(after.segments, before.segments, "nothing landed");
    // #4139: the board it would leave is no edit's board before.
    assert!(app.document_state.edit_checks.of(&path).is_empty());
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

    let via = answer["vias"][0]["id"]
        .as_str()
        .expect("the via")
        .to_string();
    let found = findings(&answer);
    let short = found
        .iter()
        .any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(short, "the via's short with P1: {answer}");
    for finding in found {
        let items = finding["items"].as_array().unwrap();
        assert!(items.iter().any(|item| item == via.as_str()), "{finding}");
    }
}

#[test]
fn a_via_clear_of_other_nets_says_there_is_no_new_finding() {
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

    assert_eq!(answer["drc"], json!([]), "{answer}");
    assert_eq!(
        answer["drc_summary"],
        "DRC: no new finding on the new copper"
    );
}

/// Net B's track 21 and net C's track 22 cross: the board's one short.
fn crossing_board() -> PcbBoard {
    let crossing = vec![
        track(21, (20.0, -3.0), (20.0, 3.0), 2),
        track(22, (17.0, 0.0), (23.0, 0.0), 3),
    ];
    serde_json::from_value(board(crossing)).unwrap()
}

/// A track a route pushed keeps its id: its short from before the route
/// is not listed when the board before it is checked, and is without.
#[test]
fn an_old_finding_of_a_pushed_track_is_not_listed() {
    let board = crossing_board();
    let rules = DrcRules::for_board(&board, &[]).expect("rules");
    let pushed = BTreeSet::from([Uuid::from_u128(21).to_string()]);
    let path = Path::new("/b/board.snxpcb");

    let compared = copper_findings::findings_on(path, &rules, Some(&board), &board, &pushed);
    assert_eq!(compared.expect("checked").complete(), Some(&[][..]));
    let alone = copper_findings::findings_on(path, &rules, None, &board, &pushed);
    let alone = alone.expect("checked");
    let alone = alone.complete().expect("a complete check");
    assert!(
        alone
            .iter()
            .any(|f| f.rule == ViolationKind::Short.rule_id()),
        "{alone:?}"
    );
}

/// A pushing route answers for the tracks it pushed, and lands with no
/// finding on them that is not new.
#[test]
fn a_pushing_route_answers_for_the_tracks_it_pushed() {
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
    let answer = answered(&mut app, "place_board_route", &operands);

    let pushed = answer["pushed"].as_array().expect("pushed");
    assert!(
        pushed.contains(&json!(Uuid::from_u128(11).to_string())),
        "{answer}"
    );
    let made = made_ids(&answer);
    for finding in findings(&answer) {
        let items = finding["items"].as_array().unwrap();
        let ours =
            |item: &Value| pushed.contains(item) || made.iter().any(|id| item == id.as_str());
        assert!(items.iter().any(ours), "{finding}");
    }
    assert!(answer["drc_summary"].as_str().is_some(), "{answer}");
}

/// The copper a route answers for: its tracks and vias, and the tracks of
/// other nets it pushed.
#[test]
fn a_routes_copper_holds_the_tracks_it_pushed() {
    let segment = |n: u128| -> Segment {
        serde_json::from_value(track(n, (0.0, 0.0), (1.0, 0.0), 1)).unwrap()
    };
    let draft = RouteDraft {
        tracks: vec![segment(31)],
        shoved: vec![segment(32)],
        ..RouteDraft::default()
    };
    let made = RouteMade {
        draft,
        joined: Vec::new(),
        layer: CopperLayer::Top,
        width_mm: 0.25,
        nets: vec![1],
    };
    let copper = route_copper(&made);
    let id = |n: u128| Uuid::from_u128(n).to_string();
    assert_eq!(copper, BTreeSet::from([id(31), id(32)]));
}

/// A check that cannot run (here a dry run whose commands would not apply)
/// answers `"drc": null`, with the reason in `drc_summary`.
#[test]
fn a_check_that_cannot_run_answers_null_with_the_reason() {
    let board = crossing_board();
    let preview = Err("the command would not apply: a reason".to_string());
    let found: copper_findings::CheckResult =
        checked_board(&board, Some(&preview)).map(|_| unreachable!("the preview did not apply"));
    let mut answer = json!({});
    copper_findings::answer_drc(&mut answer, &found);

    assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
    let why = "DRC was not run on the new copper: the command would not apply: a reason";
    assert_eq!(answer["drc_summary"], why);
    let coverage = &answer["drc_coverage"];
    assert_eq!(coverage["status"], "failed", "{answer}");
    assert_eq!(
        coverage["reasons"][0]["code"], "preview_not_applied",
        "{answer}"
    );
}

/// `place_board_quick_route` from P1 to P2 on the board at `path`, run
/// through the operand path as an agent's, and stopped before its task
/// runs: the ticket its answer waits on, and the task that runs its check.
pub(super) fn route_dispatched(app: &mut Signex, path: &Path) -> (u64, Task<Message>) {
    let command = AppCommandId::new("place_board_quick_route").unwrap();
    let document = format!("document={}", path.display());
    let operands = [document.as_str(), "start=P1.1", "end=P2.1"];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let agent = crate::app::agent::Origin::agent(Some(4242));
    match app.with_origin(agent, |app| app.run_operands(&command, &args)) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (other, _) => panic!("the route waits for its check: {other:?}"),
    }
}

/// The answer waiting on `ticket`, once `task` ran and its check landed.
pub(super) fn landed(app: &mut Signex, ticket: u64, task: Task<Message>) -> Value {
    match app.settle_deferred(ticket, task).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

/// #4114: the route lands at once; its command is answered, with the
/// findings, only once its check lands, and the thread that runs `update`
/// runs no DRC for it.
#[test]
fn a_route_is_answered_once_its_check_lands_off_the_ui_thread() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![across()]));
    let tracks = app.document_state.pcb_board(&path).unwrap().segments.len();
    let runs = copper_findings::report_runs();
    let (ticket, task) = route_dispatched(&mut app, &path);

    let now = app.document_state.pcb_board(&path).unwrap().segments.len();
    assert!(now > tracks, "the route landed at once");
    assert!(
        app.owes_copper_check(ticket),
        "its answer waits for the check"
    );
    assert_eq!(app.take_finished_edit(ticket), None, "no answer yet");
    let answer = landed(&mut app, ticket, task);
    let short = findings(&answer)
        .iter()
        .any(|f| f["rule"] == ViolationKind::Short.rule_id());
    assert!(short, "the short the route made: {answer}");
    assert!(!app.owes_copper_check(ticket), "answered once");
    assert_eq!(
        copper_findings::report_runs(),
        runs,
        "no DRC on the UI thread"
    );
}

/// The counter the test above reads counts a check on the thread that runs
/// it: two for a check of the board before and after.
#[test]
fn the_check_counter_counts_a_run_on_its_own_thread() {
    let board = crossing_board();
    let mut before = board.clone();
    before.segments[0].width *= 2.0;
    let rules = DrcRules::for_board(&board, &[]).expect("rules");
    let copper = BTreeSet::from([Uuid::from_u128(21).to_string()]);
    let runs = copper_findings::report_runs();
    let path = Path::new("/b/board.snxpcb");
    let found = copper_findings::findings_on(path, &rules, Some(&before), &board, &copper);
    assert!(found.is_ok(), "{found:?}");
    assert_eq!(copper_findings::report_runs(), runs + 2);
}

/// #4114 (docs/DECISIONS.md, 2026-12-20): an undo between the route and its
/// check landing changes the board, so the answer lists no finding of
/// either board: `"drc": null` with the reason, and the check is not run
/// again.
#[test]
fn an_undo_before_the_check_lands_answers_null_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = open(dir.path(), board(vec![across()]));
    let (ticket, task) = route_dispatched(&mut app, &path);
    let undone = app
        .document_state
        .undo_board(&path)
        .expect("the board undoes");
    assert!(undone, "the route is taken back");

    let answer = landed(&mut app, ticket, task);
    let why = "the board changed before the check finished";
    assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
    assert_eq!(answer["drc_reason"], why, "{answer}");
    let summary = answer["drc_summary"].as_str().expect("a summary line");
    assert!(summary.contains(why), "{summary}");
    assert!(
        !made_ids(&answer).is_empty(),
        "the route's own fields: {answer}"
    );
}

/// The route board with a net-A pour over (2, 2)..(12, 12) mm hatched finer
/// than a fill draws (`signex-drc`'s `failed_fills_tests`), and net B's
/// track from (5, 5) to (7, 5) mm; `shelved` shelves the pour.
fn failed_pour_board(shelved: bool) -> Value {
    with_failed_pour(board(vec![track(11, (5.0, 5.0), (7.0, 5.0), 2)]), shelved)
}

/// #4141: a pour whose fill failed is copper the check did not see, so the
/// route's answer says its check is incomplete and why; the same pour
/// shelved is no gap, and the answer is complete.
#[test]
fn a_route_beside_a_failed_pour_answers_incomplete_and_a_shelved_one_complete() {
    let answer_on = |shelved: bool| {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open(dir.path(), failed_pour_board(shelved));
        let (ticket, task) = route_dispatched(&mut app, &path);
        landed(&mut app, ticket, task)
    };
    let failed = answer_on(false);
    let shelved = answer_on(true);

    let coverage = &failed["drc_coverage"];
    assert_eq!(coverage["status"], "incomplete", "{failed}");
    assert_eq!(coverage["passes"], json!(["after"]), "{failed}");
    let reasons = coverage["reasons"].as_array().expect("reasons");
    assert_eq!(reasons.len(), 1, "{failed}");
    assert_eq!(reasons[0]["pass"], "after");
    assert_eq!(reasons[0]["code"], "drc-note-pour-not-filled");
    let message = reasons[0]["message"].as_str().expect("a message");
    assert!(message.contains(&POUR.to_string()), "{message}");
    assert_eq!(coverage["novelty"], "certain", "no check before: {failed}");
    assert_eq!(coverage["partial_findings"], json!([]), "{failed}");
    assert_eq!(failed.get("drc"), Some(&Value::Null), "{failed}");
    let summary = failed["drc_summary"].as_str().expect("a summary");
    assert!(summary.contains("incomplete"), "{summary}");
    assert!(summary.contains("partial_findings"), "{summary}");

    assert!(shelved.get("drc_coverage").is_none(), "complete: {shelved}");
    assert_eq!(shelved["drc"], json!([]), "{shelved}");
    assert_eq!(
        shelved["drc_summary"],
        "DRC: no new finding on the new copper"
    );
}
