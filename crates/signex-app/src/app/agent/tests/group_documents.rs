//! #4167: on the socket, an edit's reply that names its undo `group` also
//! names `group_documents`, every document of that group in the form
//! `revert` takes: answered at once, after its reads, after its DRC check,
//! and for a joined command (#4166) the documents of the whole group. An
//! edit that changes nothing names neither.

use serde_json::{Value, json};

use super::owed_copper::{app_with, route, route_board};
use super::{call, call_settled};

fn doc(dir: &std::path::Path, file: &str) -> String {
    dir.join(file).display().to_string()
}

/// The revision of sheet `a` in the project folder `dir`.
fn revision_of(app: &crate::app::Signex, dir: &std::path::Path) -> u64 {
    app.document_state.engines[&dir.join("a.snxsch")].revision()
}

/// Fails on the code before #4167: the reply names no `group_documents`.
#[test]
fn a_sheet_edit_names_its_sheet_unsaved_before_and_reverts_with_that_list() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = app_with(dir.path(), route_board());
    let a = doc(dir.path(), "a.snxsch");
    app.document_state
        .mark_document_dirty(&dir.path().join("a.snxsch"));

    let args = json!({"document": a, "at": [5, 0], "color": "#336699"});
    let coloured = call(&mut app, "color_net", args);
    assert_eq!(coloured["status"], "ran", "{coloured}");
    let group = coloured["data"]["group"].as_u64().expect("a group");
    let documents = coloured["data"]["group_documents"].clone();
    assert_eq!(documents, json!([a]), "{coloured}");

    let revert = json!({"document": a, "group": group, "documents": documents});
    let reverted = call(&mut app, "revert", revert);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
}

/// A request that waited for its reads names the documents of its group
/// when it is answered. Fails on the code before #4167.
#[test]
fn an_edit_answered_after_its_reads_names_its_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = app_with(dir.path(), route_board());
    let a = doc(dir.path(), "a.snxsch");
    let started = revision_of(&app, dir.path());
    // The link check of a sheet symbol's file is read off the UI thread.
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let args = json!({"document": a, "expect_revision": started, "edits": edits});
    let reply = call_settled(&mut app, "apply_edits", args);
    assert_eq!(reply["data"]["changed"], true, "{reply}");
    assert!(reply["data"]["group"].is_u64(), "{reply}");
    assert_eq!(reply["data"]["group_documents"], json!([a]), "{reply}");
}

/// A route answered after its DRC check names the board, and a command
/// joining its group names the documents of the whole group; `revert` with
/// that list takes both back. Fails on the code before #4167.
#[test]
fn a_waited_route_and_its_joined_command_name_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), route_board());
    let board = path.display().to_string();
    let before = format!("{:?}", app.document_state.pcb_board(&path));

    let routed = call_settled(&mut app, "place_board_quick_route", route(&path));
    let group = routed["data"]["group"].as_u64().expect("a group");
    assert_eq!(
        routed["data"]["group_documents"],
        json!([board]),
        "{routed}"
    );
    let outline = json!({
        "document": board, "start": "-5,-5", "end": "15,5", "join_group": group
    });
    let joined = call_settled(&mut app, "set_board_outline", outline);
    assert_eq!(joined["data"]["group"], json!(group), "{joined}");
    let documents = joined["data"]["group_documents"].clone();
    assert_eq!(documents, json!([board]), "{joined}");

    let revert = json!({"document": board, "group": group, "documents": documents});
    let reverted = call_settled(&mut app, "revert", revert);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    let after = format!("{:?}", app.document_state.pcb_board(&path));
    assert_eq!(after, before, "the route and the outline went back");
}

/// An edit that changes nothing names no group and no documents.
#[test]
fn an_edit_that_changes_nothing_names_no_group_documents() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = app_with(dir.path(), route_board());
    let a = doc(dir.path(), "a.snxsch");
    let started = revision_of(&app, dir.path());
    let args = json!({"document": a, "expect_revision": started, "edits": []});
    let reply = call(&mut app, "apply_edits", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["changed"], false, "{reply}");
    assert_eq!(reply["data"]["group"], Value::Null, "{reply}");
    let data = reply["data"].as_object().expect("an answer");
    assert!(!data.contains_key("group_documents"), "{reply}");
}
