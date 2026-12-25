//! `hello`, the capabilities exchange (#2326, S-A): it needs the token, runs
//! no command and leaves no trace but its Messages line.

use serde_json::{Value, json};

use super::{Input, app_at_work, app_in, ask_with_task, call, line, snapshot};
use crate::app::Signex;
use crate::app::agent::journal::Journal;
use crate::app::agent::journal::tests_support::journals_on;
use crate::task_driver::TaskDriver;

/// `hello` in `form`'s fields, naming the client and the rights it claims.
fn hello(app: &Signex, form: &Value) -> String {
    let mut request: Value =
        serde_json::from_str(&line(app, "hello", json!({}))).expect("a request");
    let fields = request.as_object_mut().expect("an object");
    for (name, value) in form.as_object().expect("an object") {
        fields.insert(name.clone(), value.clone());
    }
    request.to_string()
}

fn unversioned() -> Value {
    json!({"client": "probe", "grants": ["read"]})
}

fn versioned() -> Value {
    json!({"protocol": "signex-agent/1", "client": "probe", "claimed_rights": ["read"]})
}

/// The text of every agent journal in `dir`'s project folder.
fn journals(dir: &std::path::Path) -> String {
    [Journal::Edits, Journal::Access, Journal::Admission]
        .map(|journal| {
            let path = dir.join(".signex").join(journal.file_name());
            std::fs::read_to_string(path).unwrap_or_default()
        })
        .concat()
}

#[test]
fn hello_answers_the_versions_and_writes_no_row_and_no_journal_line() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_in(dir.path());
    journals_on(&mut app);
    let mut driver = TaskDriver::new();
    let held = (snapshot(&app), app.change_snapshot());
    let rows = app.ui_state.command_log.log.rows().count();

    for form in [unversioned(), versioned()] {
        let text = hello(&app, &form);
        let (reply, task) = ask_with_task(&mut app, Input::Line(text));
        driver.settle(&mut app, task).expect("settled");
        assert_eq!(
            reply,
            json!({"id": "hello", "status": "answered", "messages": [], "changed": [],
                "data": {"protocols": ["signex-agent/1"], "features": [],
                    "app_version": crate::about::VERSION}}),
            "{form}"
        );
    }

    assert_eq!((snapshot(&app), app.change_snapshot()), held);
    assert_eq!(app.ui_state.command_log.log.rows().count(), rows);
    assert!(app.agent.claimed_rights_seen.is_empty());
    assert_eq!(journals(dir.path()), "");

    // The next command is logged as ever: `hello` left the log's nesting even.
    call(&mut app, "list_documents", json!({}));
    assert_eq!(app.ui_state.command_log.log.rows().count(), rows + 1);
}

#[test]
fn hello_needs_the_token_and_takes_no_arguments() {
    let mut app = app_at_work();
    let bad = json!({"token": "0".repeat(64), "id": "hello"}).to_string();
    let reply = super::ask(&mut app, bad);
    assert_eq!(reply["id"], Value::Null, "{reply}");
    assert_eq!(reply["reason"], "the session token is missing or wrong");

    let reply = call(&mut app, "hello", json!({"document": "a"}));
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(reply["reason"], "`hello` takes no arguments");
}

/// `hello` is answered before the catalog is asked, so a command of that name
/// could never run.
#[test]
fn no_catalog_command_is_named_hello() {
    assert!(crate::command::catalog::metadata_for_str("hello").is_none());
}

/// A request in the versioned form runs a command as the other form does.
#[test]
fn a_versioned_request_runs_its_command() {
    let mut app = app_at_work();
    let mut request: Value =
        serde_json::from_str(&line(&app, "list_documents", json!({}))).expect("a request");
    let plain = super::ask(&mut app, request.to_string());
    request["protocol"] = json!("signex-agent/1");
    request["claimed_rights"] = json!(["read"]);
    let versioned = super::ask(&mut app, request.to_string());
    assert_eq!(plain["status"], "answered", "{plain}");
    assert_eq!(versioned, plain);
}

#[test]
fn an_unknown_protocol_is_refused_with_the_versions_the_app_reads() {
    let mut app = app_at_work();
    let line = r#"{"protocol":"signex-agent/9","token":"t","id":"hello"}"#;
    let reply = super::ask(&mut app, line.to_string());
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(
        reply["reason"],
        "`protocol` is `signex-agent/9`, which this Signex does not read; it reads \
         `signex-agent/1` and requests without a `protocol`"
    );
}
