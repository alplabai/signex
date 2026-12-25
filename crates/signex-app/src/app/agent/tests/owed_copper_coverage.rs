//! #4141 (docs/DECISIONS.md, 2026-12-20): over the agent socket, an edit
//! whose DRC check did not cover the board says so in `drc_coverage` and in
//! one WARN line of its reply's Messages; a check that failed is not a
//! failed edit, which stays applied once; a stale check publishes no
//! finding and no coverage line.

use std::sync::Arc;

use serde_json::{Value, json};
use signex_types::pcb::Point;

use super::owed_copper::{R1, app_with, assert_settled, drag_board, route, route_board};
use super::{Pending, call_pending, settle_pending};
use crate::app::agent::AgentMsg;
use crate::app::command::failed_pour_fixture::with_failed_pour;
use crate::app::command::{CheckFailure, CopperChecked};
use crate::app::{Message, Signex};

/// The `message` of each line of the reply's Messages.
fn lines(reply: &Value) -> Vec<String> {
    (reply["messages"].as_array().expect("messages").iter())
        .filter_map(|line| line["message"].as_str().map(str::to_string))
        .collect()
}

/// The coverage lines of the reply: "… is incomplete: <reasons>". A drag's
/// short line that says its novelty is uncertain is not one.
fn incomplete_lines(reply: &Value) -> usize {
    (lines(reply).iter())
        .filter(|line| line.contains("is incomplete: "))
        .count()
}

#[test]
fn a_route_beside_a_failed_pour_warns_once_in_its_reply() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), with_failed_pour(route_board(), false));
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    let data = &reply["data"];
    assert_eq!(data.get("drc"), Some(&Value::Null), "{reply}");
    assert_eq!(data["drc_coverage"]["status"], "incomplete", "{reply}");
    assert_eq!(incomplete_lines(&reply), 1, "{:?}", lines(&reply));
    assert_settled(&app, in_flight);
}

/// The move's dragged track beside a failed pour: its reply has the
/// coverage and the one WARN line besides the short's.
#[test]
fn a_dragging_move_beside_a_failed_pour_warns_in_its_reply() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), with_failed_pour(drag_board(), false));
    let in_flight = app.document_state.agent_edits.in_flight;
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let at = origin.to_user(Point::new(10.0, 4.0));
    let args = json!({
        "document": path.display().to_string(), "id": R1.to_string(), "at": [at.x, at.y]
    });
    let pending = call_pending(&mut app, "set_footprint_position", args);

    let reply = settle_pending(&mut app, pending);
    assert_eq!(reply["status"], "answered", "{reply}");
    let coverage = &reply["data"]["drc_coverage"];
    assert_eq!(coverage["status"], "incomplete", "{reply}");
    assert_eq!(coverage["passes"], json!(["after", "before"]), "{reply}");
    assert_eq!(coverage["novelty"], "uncertain", "{reply}");
    assert!(
        reply["data"].get("drc").is_none(),
        "a drag has no drc: {reply}"
    );
    assert_eq!(incomplete_lines(&reply), 1, "{:?}", lines(&reply));
    let said = lines(&reply);
    let short = (said.iter()).filter(|line| line.contains("touches another net's copper"));
    let short: Vec<&String> = short.collect();
    assert_eq!(short.len(), 1, "the short is still said once: {said:?}");
    assert!(
        short[0].contains("whether the move made this short is uncertain"),
        "the check before was incomplete, so the short is not called new: {said:?}"
    );
    assert!(
        !said.iter().any(|line| line.contains("now touches")),
        "{said:?}"
    );
    // Both lines reach Messages whole, past a log record's 160-byte cut.
    assert!(
        short[0].contains("the check before it was incomplete") && short[0].ends_with(')'),
        "the short line is whole: {said:?}"
    );
    let reason = (coverage["reasons"][0]["message"].as_str()).expect("the reason's message");
    assert!(reason.ends_with("widen the hatch width or gap"), "{reason}");
    let dragged = (said.iter()).find(|line| line.contains("dragged is incomplete: "));
    let dragged = dragged.expect("the drag's coverage line");
    assert!(dragged.contains(reason), "the whole reason: {dragged}");
    assert_settled(&app, in_flight);
}

/// The route's check fails in its worker: the route stays applied, once,
/// one undo group; the answer is `failed`, with one WARN line.
#[test]
fn a_failed_check_leaves_the_route_applied_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), route_board());
    let in_flight = app.document_state.agent_edits.in_flight;
    let Pending { task, mut answer } =
        call_pending(&mut app, "place_board_quick_route", route(&path));
    drop(task);
    let tracks = app.document_state.pcb_board(&path).unwrap().segments.len();
    assert!(tracks > 0, "the route landed");
    let ticket = *app.agent.owed_copper.keys().next().expect("an owed check");
    let failure = CheckFailure::new(CheckFailure::CHECK_FAILED, "the worker stopped");
    land(&mut app, ticket, Err(failure));

    let line = answer.try_recv().expect("not dropped").expect("answered");
    let reply: Value = serde_json::from_str(&line).expect("JSON");
    assert_eq!(reply["status"], "answered", "not a failed edit: {reply}");
    let data = &reply["data"];
    assert_eq!(data.get("drc"), Some(&Value::Null), "{reply}");
    assert_eq!(data["drc_coverage"]["status"], "failed", "{reply}");
    assert_eq!(data["drc_coverage"]["reasons"][0]["code"], "check_failed");
    let said = lines(&reply);
    let warned = (said.iter()).filter(|l| l.contains("DRC was not run on the new copper"));
    assert_eq!(warned.count(), 1, "{said:?}");
    let now = app.document_state.pcb_board(&path).unwrap().segments.len();
    assert_eq!(now, tracks, "applied once");
    let undone = app.document_state.undo_board(&path).expect("undoes");
    assert!(undone, "one undo group takes the route back");
    let left = app.document_state.pcb_board(&path).unwrap().segments.len();
    assert_eq!(left, 0, "the route is gone");
    assert_settled(&app, in_flight);
}

/// A board closed before its incomplete check lands: `stale`, no finding,
/// no partial finding and no coverage WARN line.
#[test]
fn a_stale_check_of_a_failed_pour_publishes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), with_failed_pour(route_board(), false));
    let in_flight = app.document_state.agent_edits.in_flight;
    let pending = call_pending(&mut app, "place_board_quick_route", route(&path));
    let index = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");
    let _closed = app.close_tab_now(index);

    let reply = settle_pending(&mut app, pending);
    let data = &reply["data"];
    assert_eq!(data.get("drc"), Some(&Value::Null), "{reply}");
    let coverage = &data["drc_coverage"];
    assert_eq!(coverage["status"], "stale", "{reply}");
    assert_eq!(coverage["reasons"][0]["code"], "board_closed", "{reply}");
    assert!(coverage.get("partial_findings").is_none(), "{reply}");
    assert_eq!(incomplete_lines(&reply), 0, "{:?}", lines(&reply));
    assert_settled(&app, in_flight);
}

fn land(app: &mut Signex, ticket: u64, found: crate::app::command::CheckResult) {
    let checked = CopperChecked {
        ticket,
        found: Arc::new(found),
        checks: Vec::new(),
    };
    let task = app.update(Message::Agent(AgentMsg::CopperChecked(Box::new(checked))));
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the answer settled");
}
