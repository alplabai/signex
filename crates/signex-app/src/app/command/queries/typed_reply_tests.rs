//! #2326: the answers with a reply type keep the JSON they had before they
//! got one, whole objects and `null`s included, and match the schema
//! `describe` serves for them.

use serde_json::{Value, json};
use signex_commands::catalog::all_command_ids;
use signex_commands::reply::output_schema;

use super::schema_check;
use super::tests::{SHEET, answer, app_with, path, refusal, uid};
use crate::app::agent::tests::app_at_work;

/// `reply`, once it matches the schema of the answer of `id`. The check
/// tests take each report through it.
pub(super) fn assert_typed(id: &str, reply: Value) -> Value {
    let schema = output_schema(id).unwrap_or_else(|| panic!("`{id}` has no reply type"));
    if let Err(why) = schema_check::matches(&schema, &reply) {
        panic!("the answer of `{id}` is off its schema: {why}\n{reply}");
    }
    reply
}

#[test]
fn describe_and_list_documents_answer_as_their_schemas_say() {
    let mut app = app_at_work();
    assert_typed("list_documents", answer(&mut app, "list_documents", &[]));
    for id in all_command_ids() {
        let reply = answer(&mut app, "describe", &[&format!("command={id}")]);
        let reply = assert_typed("describe", reply);
        assert_eq!(reply["id"], id);
        assert_eq!(
            reply["output_schema"],
            output_schema(id).unwrap_or(Value::Null)
        );
    }
}

/// The operands a client reads from `describe` are the ones it may send.
#[test]
fn the_input_schema_takes_the_operands_a_command_takes() {
    let mut app = app_at_work();
    let described = answer(&mut app, "describe", &["command=set_footprint_position"]);
    let schema = &described["input_schema"];
    let sheet = path("a.snxpcb").display().to_string();
    for args in [
        json!({"document": sheet, "ids": "R1,R2", "at": "1,2"}),
        json!({"document": sheet, "ids": ["R1", "R2"], "at": [1.0, 2]}),
    ] {
        assert_eq!(schema_check::matches(schema, &args), Ok(()), "{args}");
    }
    for args in [
        json!({"ids": "R1", "at": "1,2"}),
        json!({"document": sheet, "nope": 1}),
        json!({"document": sheet, "at": [1.0]}),
    ] {
        assert!(schema_check::matches(schema, &args).is_err(), "{args}");
    }
}

#[test]
fn describe_refuses_an_unknown_command_with_the_ids_close_to_it() {
    let mut app = app_with(&[]);
    let reason = refusal(&mut app, "describe", &["command=lst_documents"]);
    assert!(
        reason.starts_with("unknown command `lst_documents`; did you mean `list_documents`"),
        "{reason}"
    );
}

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
                "save_refused": null,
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
                "save_refused": null,
            }],
        })
    );
    assert_eq!(
        answer(&mut app, "list_documents", &["kind=pcb"]),
        json!({"count": 0, "documents": []})
    );
}
