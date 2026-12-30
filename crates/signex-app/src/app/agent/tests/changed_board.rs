//! #4285: the reply's `changed` lists a board on every edit that changes
//! it, the second one before a save included; a read, and an edit that
//! changes nothing, list nothing; sheets list every edit, as before.

use serde_json::{Value, json};

use super::{app_in, app_with_board, call};
use crate::app::Signex;

/// Set the board's pours stage to the pour `n` (a board edit, one step).
fn set_pours(app: &mut Signex, board: &str, n: u128) -> Value {
    let pour = uuid::Uuid::from_u128(n).to_string();
    let reply = call(
        app,
        "layout_plan_set",
        json!({"document": board, "stage": "pours", "pours": pour}),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    reply
}

#[test]
fn every_edit_of_an_unsaved_board_lists_it_in_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());

    let first = set_pours(&mut app, &board, 1);
    assert_eq!(first["changed"], json!([board]), "{first}");
    assert!(
        app.document_state
            .is_document_dirty(std::path::Path::new(&board))
    );

    let second = set_pours(&mut app, &board, 2);
    assert_eq!(second["data"]["changed"], true, "{second}");
    assert_eq!(
        second["changed"],
        json!([board]),
        "already unsaved: {second}"
    );

    let read = call(&mut app, "layout_plan_get", json!({"document": board}));
    assert_eq!(read["changed"], json!([]), "a read changes nothing: {read}");

    let same = set_pours(&mut app, &board, 2);
    assert_eq!(same["data"]["changed"], false, "{same}");
    assert_eq!(
        same["changed"],
        json!([]),
        "an edit that changes nothing: {same}"
    );
}

#[test]
fn every_edit_of_an_unsaved_sheet_still_lists_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let sheet = dir.path().join("a.snxsch");
    let doc = sheet.display().to_string();
    for at in [[20, 20], [30, 30]] {
        let revision = app.document_state.engines[&sheet].revision();
        let edits = json!([{"id": "place_junction", "args": {"at": at}}]);
        let reply = call(
            &mut app,
            "apply_edits",
            json!({"document": doc, "expect_revision": revision, "edits": edits}),
        );
        assert_eq!(reply["status"], "answered", "{reply}");
        assert_eq!(reply["changed"], json!([doc]), "{reply}");
    }
}

#[test]
fn rev4369_every_edit_of_an_unsaved_block_diagram_lists_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let project = app.document_state.projects[0].id;
    let Ok(path) = app.new_block_diagram_in(project, Some("System")) else {
        panic!("no diagram");
    };
    let doc = path.display().to_string();
    for name in ["A", "B"] {
        let reply = super::call_settled(
            &mut app,
            "block_add",
            json!({"document": doc, "name": name}),
        );
        assert_eq!(reply["status"], "answered", "{reply}");
        let revision = app.document_state.document_revision(&path);
        println!("{name}: {reply} revision {revision:?}");
        assert_eq!(reply["changed"], json!([doc]), "{name}: {reply}");
    }
}
