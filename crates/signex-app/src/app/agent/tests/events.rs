//! The `events` of a reply (#2326; `docs/AGENT_SOCKET.md`, "Events"): which
//! collections of which sheets the request changed, its own only.

use serde_json::{Value, json};

use super::{app_at_work, call, call_as, end_the_wire, path, revision};
use crate::app::Signex;
use crate::app::root_binding::folder_key;

fn junction_args(app: &Signex, file: &str) -> Value {
    json!({
        "document": path(file).display().to_string(),
        "expect_revision": revision(app, file),
        "edits": [{"id": "place_junction", "args": {"at": [20, 20]}}],
    })
}

fn collections(event: &Value) -> Vec<&str> {
    let names = event["collections"].as_array().expect("a list");
    names.iter().map(|n| n.as_str().expect("a name")).collect()
}

/// The one event of `reply`, on `file` for `cause`.
fn only_event<'a>(reply: &'a Value, file: &str, cause: &str) -> &'a Value {
    let events = reply["events"].as_array();
    let events = events.unwrap_or_else(|| panic!("no events: {reply}"));
    assert_eq!(events.len(), 1, "{reply}");
    let event = &events[0];
    assert_eq!(event["event"], "document_changed", "{reply}");
    let key = folder_key(&path(file)).expect("a key");
    assert_eq!(event["document"], json!(key), "{reply}");
    assert_eq!(event["cause"], cause, "{reply}");
    event
}

#[test]
fn an_edit_names_its_sheet_and_what_changed_on_it_and_a_revert_says_step() {
    let mut app = app_at_work();
    end_the_wire(&mut app);
    let args = junction_args(&app, "b.snxsch");
    let applied = call(&mut app, "apply_edits", args);
    let event = only_event(&applied, "b.snxsch", "edit");
    assert!(collections(event).contains(&"junctions"), "{applied}");

    let group = applied["data"]["group"].as_u64().expect("a group");
    let doc = path("b.snxsch").display().to_string();
    let args = json!({"document": doc, "group": group});
    let reverted = call(&mut app, "revert", args);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    let event = only_event(&reverted, "b.snxsch", "step");
    assert!(collections(event).contains(&"junctions"), "{reverted}");
}

#[test]
fn a_call_across_two_sheets_and_its_revert_have_one_event_per_sheet() {
    let mut app = app_at_work();
    end_the_wire(&mut app);
    let files = ["a.snxsch", "b.snxsch"];
    let [a, b] = files.map(|file| path(file).display().to_string());
    let args = json!({
        "document": a,
        "expect_revision": revision(&app, "a.snxsch"),
        "expect_revisions": {b.clone(): revision(&app, "b.snxsch")},
        "edits": [
            {"id": "place_junction", "args": {"at": [20, 20]}},
            {"id": "place_junction", "args": {"at": [20, 20], "document": b}},
            {"id": "place_junction", "args": {"at": [30, 30]}},
        ],
    });
    let applied = call(&mut app, "apply_edits", args);
    let group = applied["data"]["group"].as_u64().expect("a group");
    let args = json!({"document": a, "group": group, "documents": [a, b]});
    let reverted = call(&mut app, "revert", args);

    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    for (reply, cause) in [(&applied, "edit"), (&reverted, "step")] {
        let events = reply["events"].as_array().expect("events");
        assert_eq!(events.len(), files.len(), "{reply}");
        for file in files {
            let key = json!(folder_key(&path(file)).expect("a key"));
            let event = events.iter().find(|event| event["document"] == key);
            let event = event.unwrap_or_else(|| panic!("none on {file}: {reply}"));
            assert_eq!(event["cause"], cause, "{reply}");
            assert!(collections(event).contains(&"junctions"), "{reply}");
        }
    }
}

#[test]
fn a_query_a_preview_and_a_refusal_have_no_events_key() {
    let mut app = app_at_work();
    let list = call(&mut app, "list_documents", json!({}));
    let args = junction_args(&app, "b.snxsch");
    let previewed = call(&mut app, "preview_edits", args);
    let mut args = junction_args(&app, "b.snxsch");
    let unknown = json!({"id": "set_object_position", "args": {
        "id": "00000000-0000-0000-0000-00000000dead", "at": [0, 0]}});
    args["edits"].as_array_mut().expect("a list").push(unknown);
    let refused = call(&mut app, "apply_edits", args);

    assert_eq!(list["status"], "answered", "{list}");
    assert_eq!(previewed["status"], "answered", "{previewed}");
    assert_eq!(refused["status"], "refused", "{refused}");
    for reply in [list, previewed, refused] {
        assert_eq!(reply.get("events"), None, "{reply}");
    }
}

#[test]
fn a_client_gets_the_events_of_its_own_request_only() {
    let mut app = app_at_work();
    let args = junction_args(&app, "b.snxsch");
    let first = call_as(&mut app, 1, "apply_edits", args);
    only_event(&first, "b.snxsch", "edit");

    let list = call_as(&mut app, 2, "list_documents", json!({}));
    assert_eq!(list.get("events"), None, "{list}");
    let args = junction_args(&app, "a.snxsch");
    let second = call_as(&mut app, 2, "apply_edits", args);
    only_event(&second, "a.snxsch", "edit");
}
