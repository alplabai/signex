//! A request of an agent that waits for the person's Allow.

use iced::Task;
use iced::futures::channel::oneshot::Receiver;
use serde_json::Value;

use super::Scene;
use crate::app::Message;
use crate::app::agent::tests::ask_the_person;
use crate::app::agent::{AgentMsg, ApprovalAnswer};

pub(super) type Reply = Receiver<String>;

/// Send `id` with `args`; it waits for the person.
pub(super) fn ask(scene: &mut Scene, id: &str, args: Value) -> Reply {
    let reply = ask_the_person(&mut scene.app, id, args);
    assert_eq!(scene.app.agent.permission.pending.len(), 1, "it waits");
    reply
}

pub(super) fn allow(scene: &mut Scene) -> Task<Message> {
    let pending = &scene.app.agent.permission.pending;
    let ticket = *pending.keys().next().expect("a request waits");
    let answer = ApprovalAnswer::Allow;
    let answered = Message::Agent(AgentMsg::ApprovalAnswered { ticket, answer });
    scene.app.update(answered)
}

pub(super) fn read(mut reply: Reply) -> Value {
    let line = reply.try_recv().expect("sent").expect("answered");
    serde_json::from_str(&line).expect("a reply is JSON")
}

pub(super) fn assert_ran(reply: &Value) {
    let status = reply["status"].as_str().unwrap_or_default();
    assert!(["ran", "answered"].contains(&status), "{reply}");
}

pub(super) fn assert_turned_away(reply: &Value, words: &[&str]) {
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    for word in words {
        assert!(reason.contains(word), "it does not say {word:?}: {reason}");
    }
}
