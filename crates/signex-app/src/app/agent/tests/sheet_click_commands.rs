//! #4418: an edit of a sheet's click tool asked for on the agent socket is
//! one labelled undo step of the client's on the sheet it names, and one sent
//! without a sheet is refused.

use serde_json::json;

use super::{app_in, call};

#[test]
fn an_edit_is_one_step_of_the_client_and_needs_its_sheet() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_in(dir.path());
    let path = dir.path().join("a.snxsch");
    let steps = app.document_state.engines[&path].undo_position();

    let nowhere = json!({"at": [2.54, 2.54]});
    let reply = call(&mut app, "add_bus_entry", nowhere);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(app.document_state.engines[&path].undo_position(), steps);

    let named = json!({"document": path.display().to_string(), "at": [2.54, 2.54]});
    let reply = call(&mut app, "add_bus_entry", named);
    assert_eq!(reply["status"], "answered", "{reply}");
    let engine = &app.document_state.engines[&path];
    assert_eq!(engine.undo_position(), steps + 1);
    let entry = engine.document().bus_entries[0].uuid.to_string();
    assert_eq!(reply["data"]["ids"], json!([entry]), "{reply}");
    let labels = &app.document_state.agent_edits.labels;
    assert_eq!(labels.len(), 1);
    assert!(labels.values().any(|label| label.contains("add_bus_entry")));
}
