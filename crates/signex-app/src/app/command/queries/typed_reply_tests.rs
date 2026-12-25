//! #2326: the answers with a reply type keep the JSON they had before they
//! got one, whole objects and `null`s included.

use serde_json::json;

use super::tests::{SHEET, answer, app_with, path, uid};
use crate::app::agent::tests::app_at_work;

#[test]
fn list_documents_answers_with_every_key_of_a_document_of_a_project() {
    let mut app = app_at_work();
    let project_id = app.document_state.projects[0]
        .data
        .document_id
        .expect("the fixture's project has an id")
        .to_string();
    let project = path("P.snxprj").display().to_string();
    let listed = answer(&mut app, "list_documents", &["name=a"]);
    assert_eq!(
        listed,
        json!({
            "count": 1,
            "documents": [{
                "id": uid(100).to_string(),
                "kind": "schematic",
                "path": path("a.snxsch").display().to_string(),
                "name": "a",
                "project": {"id": project_id, "path": project, "name": "P"},
                "loaded": true,
                "dirty": false,
                "read_only": false,
                "saving": false,
                "open_in_window": false,
            }],
        })
    );
}

/// What is not there is a `null`, never a key left out.
#[test]
fn list_documents_answers_null_for_a_project_that_is_not_there() {
    let mut app = app_with(&[("loose.snxsch", SHEET)]);
    assert_eq!(
        answer(&mut app, "list_documents", &[]),
        json!({
            "count": 1,
            "documents": [{
                "id": uid(SHEET).to_string(),
                "kind": "schematic",
                "path": path("loose.snxsch").display().to_string(),
                "name": "loose",
                "project": null,
                "loaded": true,
                "dirty": false,
                "read_only": false,
                "saving": false,
                "open_in_window": false,
            }],
        })
    );
    assert_eq!(
        answer(&mut app, "list_documents", &["kind=pcb"]),
        json!({"count": 0, "documents": []})
    );
}
