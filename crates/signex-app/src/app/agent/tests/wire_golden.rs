//! The bytes of the unversioned wire (#1924), pinned: a client written
//! before the protocol had a version reads and sends exactly these lines.

use serde_json::json;
use signex_commands::agent::{MessageLine, Status, reply_line};

use super::{AgentCall, AgentMsg, AgentReply, Input, app_at_work};
use crate::app::root_binding::folder_key;
use crate::app::{Message, Signex};

/// The reply line to `text`, as it goes back on the socket.
fn raw_reply(app: &mut Signex, text: &str) -> String {
    let (reply, mut answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4242),
        input: Input::Line(text.to_string()),
        reply,
    };
    let _task = app.update(Message::Agent(AgentMsg::Request(call)));
    answer
        .try_recv()
        .expect("the app did not drop the reply")
        .expect("the app answered inside update")
}

fn token(app: &Signex) -> String {
    app.agent.token().expect("a token").as_str().to_string()
}

#[test]
fn a_reply_line_of_each_status_keeps_its_bytes() {
    let said = [MessageLine {
        level: "WARN",
        message: "one \"line\"".into(),
    }];
    let changed = ["/p/a.snxsch".to_string()];
    assert_eq!(
        reply_line(
            Some("color_net"),
            Status::Ran,
            None,
            None,
            None,
            &said,
            (&changed, &[])
        ),
        r#"{"id":"color_net","status":"ran","messages":[{"level":"WARN","message":"one \"line\""}],"changed":["/p/a.snxsch"]}"#
    );
    let data = json!({"revision": 3, "applied": 1});
    assert_eq!(
        reply_line(
            Some("apply_edits"),
            Status::Answered,
            None,
            None,
            Some(&data),
            &[],
            (&[], &[])
        ),
        r#"{"id":"apply_edits","status":"answered","data":{"applied":1,"revision":3},"messages":[],"changed":[]}"#
    );
    assert_eq!(
        reply_line(
            Some("revert"),
            Status::Refused,
            Some("why"),
            Some("later-step"),
            None,
            &[],
            (&[], &[])
        ),
        r#"{"id":"revert","status":"refused","reason":"why","code":"later-step","messages":[],"changed":[]}"#
    );
    assert_eq!(
        reply_line(
            None,
            Status::Failed,
            Some("it did not finish"),
            None,
            None,
            &[],
            (&[], &[])
        ),
        r#"{"id":null,"status":"failed","reason":"it did not finish","messages":[],"changed":[]}"#
    );
}

/// A line that is no request is answered with a null id and these exact
/// words, the reader's own list of field names included.
#[test]
fn a_line_that_is_no_request_is_refused_in_the_same_words() {
    let mut app = app_at_work();
    for (line, reason) in [
        (
            "not json",
            "malformed request: expected ident at line 1 column 2",
        ),
        (
            r#"{"id":"undo"}"#,
            "malformed request: missing field `token` at line 1 column 13",
        ),
        (
            r#"{"token":"t","id":"undo","extra":1}"#,
            "malformed request: unknown field `extra`, expected one of `token`, `id`, `args`, `client`, `grants`, `if_revision`, `mode` at line 1 column 32",
        ),
        (
            r#"{"token":"t","id":"undo","claimed_rights":["read"]}"#,
            "malformed request: unknown field `claimed_rights`, expected one of `token`, `id`, `args`, `client`, `grants`, `if_revision`, `mode` at line 1 column 41",
        ),
        (
            r#"{"token":"t","id":"undo","args":{"at":null}}"#,
            "operand `at` must be a string, number, boolean or [x, y]",
        ),
        (
            r#"{"token":"t","id":"undo","mode":"yolo"}"#,
            "`mode` is `yolo`, which is not a permission mode (plan, manual, auto-edit or full-auto).",
        ),
        (
            r#"{"token":"t","id":"undo"}"#,
            "the session token is missing or wrong",
        ),
    ] {
        let expected = json!(reason);
        assert_eq!(
            raw_reply(&mut app, line),
            format!(
                r#"{{"id":null,"status":"refused","reason":{expected},"messages":[],"changed":[]}}"#
            ),
            "{line}"
        );
    }
}

/// A full unversioned request, `grants` and `mode` included, is served.
#[test]
fn an_unversioned_request_with_every_field_is_served() {
    let mut app = app_at_work();
    let token = token(&app);
    let doc = json!(super::path("a.snxsch").display().to_string());
    let line = format!(
        r#"{{"token":"{token}","id":"apply_edits","args":{{"document":{doc},"edits":[{{"id":"place_junction","args":{{"at":[20,20]}}}}],"expect_revision":{revision}}},"client":"signex-cli","grants":["read","edit"],"if_revision":{revision},"mode":"full-auto"}}"#,
        revision = super::revision(&app, "a.snxsch"),
    );
    let reply = raw_reply(&mut app, &line);
    assert!(
        reply.starts_with(r#"{"id":"apply_edits","status":"answered","data":{"#),
        "{reply}"
    );
    // `events` is the one field a reply gained since: it has one form for both
    // requests, and a client ignores a field it does not know.
    let key = folder_key(&super::path("a.snxsch")).expect("a key");
    let key = serde_json::to_string(&key).expect("a key is JSON");
    assert!(
        reply.ends_with(&format!(
            r#""messages":[{{"level":"INFO","message":"Command client: place_junction: 1 edit(s) applied to a.snxsch (undo group 0)"}}],"changed":[{doc}],"events":[{{"event":"document_changed","document":{key},"collections":["junctions"],"cause":"edit"}}]}}"#
        )),
        "{reply}"
    );
    let unknown = raw_reply(
        &mut app,
        &format!(r#"{{"token":"{token}","id":"no_such_command_at_all"}}"#),
    );
    assert_eq!(
        unknown,
        r#"{"id":"no_such_command_at_all","status":"refused","reason":"unknown command `no_such_command_at_all`","messages":[],"changed":[]}"#
    );
}
