//! The reply line. It is the envelope the headless runner prints
//! (`signex-cli`), with the command id first. A reader ignores a field it does
//! not know, so the app may add one.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Event;

/// The longest reply line a client reads, in bytes, newline included. An
/// answer that would not fit is refused by the command that makes it
/// (`render_view`, #3075).
pub const MAX_REPLY_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// The command ran and changed or did what it names.
    Ran,
    /// A query ran; its answer is in `data`.
    Answered,
    /// Nothing ran: the policy or the app said no, with a reason.
    Refused,
    /// The command ran and did not succeed, or never finished.
    Failed,
}

impl Status {
    pub const fn is_ok(self) -> bool {
        matches!(self, Self::Ran | Self::Answered)
    }
}

/// One entry of the app's Messages log, as it was logged during a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MessageLine {
    pub level: &'static str,
    pub message: String,
}

#[derive(Serialize)]
struct WireReply<'a> {
    id: Option<&'a str>,
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'a str>,
    /// The name of a refusal that has one (#4132).
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<&'a Value>,
    messages: &'a [MessageLine],
    changed: &'a [String],
    #[serde(skip_serializing_if = "<[Event]>::is_empty")]
    events: &'a [Event],
}

/// One reply line, without its newline. `code` is the name of a refusal
/// that has one; `events` says how the documents of `changed` changed.
pub fn reply_line(
    id: Option<&str>,
    status: Status,
    reason: Option<&str>,
    code: Option<&str>,
    data: Option<&Value>,
    messages: &[MessageLine],
    (changed, events): (&[String], &[Event]),
) -> String {
    let reply = WireReply {
        id,
        status,
        reason,
        code,
        data,
        messages,
        changed,
        events,
    };
    serde_json::to_string(&reply).unwrap_or_else(|error| {
        format!(r#"{{"id":null,"status":"failed","reason":"reply not encodable: {error}","messages":[],"changed":[]}}"#)
    })
}

/// What the app answered, in the headless runner's terms.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub id: Option<String>,
    pub status: Status,
    pub reason: Option<String>,
    /// The name of a refusal that has one (#4132).
    pub code: Option<String>,
    pub data: Option<Value>,
    pub messages: Vec<MessageLine>,
    pub changed: Vec<String>,
    /// How the documents of `changed` changed, where the app says it.
    pub events: Vec<Event>,
}

/// One reply line of the app. Anything that is not the documented shape is an
/// error: a status is never guessed.
pub fn parse_reply(line: &str) -> Result<Reply, String> {
    let bad = |why: &str| format!("the running Signex sent a reply that is not understood: {why}");
    let Value::Object(mut object) = serde_json::from_str(line).map_err(|e| bad(&e.to_string()))?
    else {
        return Err(bad("not an object"));
    };
    let status = match object.get("status").and_then(Value::as_str) {
        Some("ran") => Status::Ran,
        Some("answered") => Status::Answered,
        Some("refused") => Status::Refused,
        Some("failed") => Status::Failed,
        _ => return Err(bad("no known status")),
    };
    let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_string);
    let messages = object
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("no messages"))?
        .iter()
        .map(|item| {
            let level = match item.get("level").and_then(Value::as_str) {
                Some("ERROR") => "ERROR",
                Some("WARN") => "WARN",
                Some("INFO") => "INFO",
                Some("DEBUG") => "DEBUG",
                Some("TRACE") => "TRACE",
                _ => return Err(bad("a message with no known level")),
            };
            let message = text(item.get("message")).ok_or_else(|| bad("a message with no text"))?;
            Ok(MessageLine { level, message })
        })
        .collect::<Result<_, String>>()?;
    let changed = object
        .get("changed")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("no changed list"))?
        .iter()
        .map(|item| text(Some(item)).ok_or_else(|| bad("a changed entry that is not text")))
        .collect::<Result<_, String>>()?;
    // A newer app may send an event this client does not know: left out.
    let events = object
        .get("events")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|event| Event::deserialize(event).ok())
        .collect();
    Ok(Reply {
        id: text(object.get("id")),
        status,
        reason: text(object.get("reason")),
        code: text(object.get("code")),
        data: object.remove("data"),
        messages,
        changed,
        events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_read_as_the_headless_result_and_anything_else_is_an_error() {
        let reply = parse_reply(
            r#"{"id":"x","status":"refused","reason":"why","data":{"n":1},
                "messages":[{"level":"WARN","message":"m"}],"changed":["a"]}"#,
        )
        .unwrap();
        assert_eq!(reply.id.as_deref(), Some("x"));
        assert_eq!(reply.status, Status::Refused);
        assert_eq!(reply.reason.as_deref(), Some("why"));
        assert_eq!(reply.data, Some(serde_json::json!({"n": 1})));
        assert_eq!(
            reply.messages,
            [MessageLine {
                level: "WARN",
                message: "m".into()
            }]
        );
        assert_eq!(reply.changed, ["a"]);
        for bad in [
            "not json",
            "[]",
            r#"{"status":"ok","messages":[],"changed":[]}"#,
            r#"{"status":"ran","changed":[]}"#,
            r#"{"status":"ran","messages":[{"level":"LOUD","message":"m"}],"changed":[]}"#,
            r#"{"status":"ran","messages":[],"changed":[1]}"#,
        ] {
            let why = parse_reply(bad).unwrap_err();
            assert!(why.contains("not understood"), "{bad}: {why}");
        }
    }

    /// A newer app may add a field to its replies: this client reads past it.
    #[test]
    fn a_reply_with_a_field_this_client_does_not_know_still_reads() {
        let known = r#"{"id":"x","status":"ran","messages":[],"changed":[]}"#;
        let newer = r#"{"id":"x","status":"ran","events":[1],"messages":[],"changed":[]}"#;
        assert_eq!(parse_reply(newer), parse_reply(known));
        assert!(parse_reply(newer).is_ok());
    }

    /// The bytes of an event, there and back; one of a kind this client does
    /// not know is left out and the rest still read.
    #[test]
    fn an_event_is_read_as_it_was_written_and_an_unknown_one_is_left_out() {
        let document = signex_io::StoreKey::root("/")
            .and_then(|root| root.join("p"))
            .and_then(|folder| folder.join("a.snxsch"))
            .expect("a key");
        let events = [Event::DocumentChanged {
            document,
            collections: vec!["wires".into(), "junctions".into()],
            cause: crate::agent::EventCause::Edit,
        }];
        let changed = ["/p/a.snxsch".to_string()];
        let line = reply_line(
            Some("x"),
            Status::Ran,
            None,
            None,
            None,
            &[],
            (&changed, &events),
        );
        let event = r#"{"event":"document_changed","document":{"root":"/","names":["p","a.snxsch"]},"collections":["wires","junctions"],"cause":"edit"}"#;
        assert_eq!(
            line,
            format!(
                r#"{{"id":"x","status":"ran","messages":[],"changed":["/p/a.snxsch"],"events":[{event}]}}"#
            )
        );
        assert_eq!(parse_reply(&line).expect("reads").events, events);
        let newer = line.replace(event, &format!(r#"{{"event":"later"}},{event}"#));
        assert_eq!(parse_reply(&newer).expect("reads").events, events);
    }
}
