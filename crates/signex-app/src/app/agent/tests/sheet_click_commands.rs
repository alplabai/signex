//! #4418: an edit of a sheet's click tool asked for on the agent socket is
//! one labelled undo step of the client's on the sheet it names, and one sent
//! without a sheet is refused.

use serde_json::json;

use super::{app_in, call, fixture};

/// The person has `b` in view, on a grid of its own: the client's edit is
/// judged on the grid of the sheet it names, and lands there.
#[test]
fn an_edit_is_checked_on_the_sheet_it_names_and_not_on_the_one_in_view() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_in(dir.path());
    let (named, in_view) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    assert_eq!(app.document_state.active_path.as_ref(), Some(&in_view));
    fixture::set_sheet_grid(&mut app, &named, 0.5);
    fixture::set_sheet_grid(&mut app, &in_view, 1.27);
    let entries = |app: &crate::app::Signex, path: &std::path::Path| {
        let engine = &app.document_state.engines[path];
        engine.document().bus_entries.len()
    };
    let (before, seen) = (entries(&app, &named), entries(&app, &in_view));
    let document = named.display().to_string();

    let off = json!({"document": document, "at": [50.8, 50.8]});
    let reply = call(&mut app, "add_bus_entry", off);
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("the 0.5 mm grid"), "{reason}");

    let fits = json!({"document": document, "at": [50.5, 50.5]});
    let reply = call(&mut app, "add_bus_entry", fits);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(entries(&app, &named), before + 1);
    assert_eq!(
        entries(&app, &in_view),
        seen,
        "nothing on the sheet in view"
    );
}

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
