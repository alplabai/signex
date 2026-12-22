//! #4166: a route on the socket that waits for its DRC check (#4114) names
//! its undo group in its answer and is recorded as the client's step, as an
//! edit answered at once is (#4075); a later board command of the client
//! joins that group with `join_group`, and one `revert` takes both back.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::UndoGroupId;
use uuid::Uuid;

use super::call_settled;
use super::owed_copper::{app_with, pad, route, route_board};
use crate::app::Signex;
use crate::app::command::agent_edit_join_group_tests::held_state;

/// Fails on the base code: the route's answer names no `group`, so there is
/// no group to join or revert.
#[test]
fn a_waited_route_names_its_group_and_a_later_command_joins_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), route_board());
    let snapshot = |app: &crate::app::Signex| format!("{:?}", app.document_state.pcb_board(&path));
    let before = snapshot(&app);

    let reply = call_settled(&mut app, "place_board_quick_route", route(&path));
    assert_eq!(reply["status"], "answered", "{reply}");
    let group = reply["data"]["group"]
        .as_u64()
        .expect("the route names its group");
    let edits = &app.document_state.agent_edits;
    assert!(
        edits.labels.contains_key(&UndoGroupId::new(group)),
        "the route is the client's step"
    );

    let document = path.display().to_string();
    let outline = json!({
        "document": document, "start": "-5,-5", "end": "15,5", "join_group": group
    });
    let joined = call_settled(&mut app, "set_board_outline", outline);
    assert_eq!(joined["data"]["group"], json!(group), "{joined}");
    let engine = app.document_state.board_engine(&path).expect("the board");
    // The joined outline folded into the route's step (#4166).
    assert_eq!(engine.undo_group_top_len(UndoGroupId::new(group)), 1);
    assert_eq!(engine.undo_len(), 1, "one step of the undo depth");

    let revert = json!({"document": document, "group": group});
    let reverted = call_settled(&mut app, "revert", revert);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert_eq!(
        snapshot(&app),
        before,
        "the route and the outline went back"
    );
}

/// Net A's pads P1 at (0, 0), P2 at (10, 0) and P3 at (20, 0), and net B's
/// `segments`.
fn three_pads(segments: Vec<Value>) -> Value {
    json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}, {"number": 2, "name": "B"}],
        "footprints": [pad(1, 0.0), pad(2, 10.0), pad(3, 20.0)],
        "segments": segments
    })
}

/// Net B's closed square around P3, (18, -2)..(22, 2): no route reaches P3.
fn walled_p3() -> Vec<Value> {
    let corners = [(18.0, -2.0), (22.0, -2.0), (22.0, 2.0), (18.0, 2.0)];
    (0..4)
        .map(|i: usize| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            json!({
                "uuid": Uuid::from_u128(31 + i as u128),
                "start": {"x": a.0, "y": a.1}, "end": {"x": b.0, "y": b.1},
                "width": 0.25, "layer": "TopCopper", "net": 2
            })
        })
        .collect()
}

/// P1 routed to P2 on the socket: the group its answer names.
fn routed_group(app: &mut Signex, path: &Path) -> u64 {
    let reply = call_settled(app, "place_board_quick_route", route(path));
    assert_eq!(reply["status"], "answered", "{reply}");
    reply["data"]["group"]
        .as_u64()
        .expect("the route names its group")
}

fn route_net_joining(path: &Path, group: u64) -> Value {
    json!({"document": path.display().to_string(), "net": "A", "join_group": group})
}

/// #4166 / #4118: a `route_net` joined to an earlier route is one step with
/// it for the person's Undo and Redo and for `revert`. Fails while
/// `route_net` is not in `JOINS_UNDO_GROUP`: `join_group` does not parse.
#[test]
fn a_route_net_joined_to_a_route_is_one_step_for_undo_and_revert() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), three_pads(Vec::new()));
    let snapshot = |app: &Signex| format!("{:?}", app.document_state.pcb_board(&path));
    let before = snapshot(&app);
    let group = routed_group(&mut app, &path);

    let joined = call_settled(&mut app, "route_net", route_net_joining(&path, group));

    assert_eq!(joined["status"], "answered", "{joined}");
    assert_eq!(joined["data"]["group"], json!(group), "{joined}");
    let routed = joined["data"]["routed"].as_array().map(Vec::len);
    assert_eq!(routed, Some(1), "P2 to P3 was routed: {joined}");
    let after = snapshot(&app);
    let engine = app.document_state.board_engine(&path).expect("the board");
    assert_eq!(engine.undo_len(), 1, "one step of the undo depth");
    assert_eq!(engine.undo_group_top_len(UndoGroupId::new(group)), 1);

    assert!(app.step_board_history(&path, true), "the person's Undo");
    assert_eq!(snapshot(&app), before, "one Undo takes both back");
    assert!(app.step_board_history(&path, false), "the person's Redo");
    assert_eq!(snapshot(&app), after, "one Redo brings both back");

    let document = path.display().to_string();
    let reverted = call_settled(
        &mut app,
        "revert",
        json!({"document": document, "group": group}),
    );
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert_eq!(snapshot(&app), before, "one revert takes both back");
}

/// #4166 / #4118: a joined `route_net` that routes nothing is refused and
/// leaves the board, its unsaved mark, both stacks, the client steps and
/// the group's record as they were, the group still the newest step.
#[test]
fn a_joined_route_net_that_routes_nothing_leaves_the_group_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), three_pads(walled_p3()));
    let group = routed_group(&mut app, &path);
    let id = UndoGroupId::new(group);
    let before = held_state(&app, &path);
    let record = |app: &Signex| format!("{:?}", app.document_state.undo_groups.get(&id));
    let record_before = record(&app);

    let reply = call_settled(&mut app, "route_net", route_net_joining(&path, group));

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().expect("a reason");
    assert!(
        !reason.contains("join_group"),
        "refused for the route: {reply}"
    );
    assert_eq!(held_state(&app, &path), before, "content, stacks, steps");
    assert_eq!(record(&app), record_before, "the group's record");
    let engine = app.document_state.board_engine(&path).expect("the board");
    assert_eq!(engine.next_undo_group(), Some(id), "the group is on top");
}
