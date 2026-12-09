//! ADR-0008 D7, "Consent" (SS-0b part 3, #3720; exit check 5): an Ask opens a
//! consent ticket bound to a hash of the request and the revision of every
//! document of its project; only the window's `Person`-stamped answer
//! records an answer; the request uses it once, and only while the hash
//! still matches.

use iced::futures::channel::oneshot;
use serde_json::{Value, json};
use signex_commands::admission::RuleId;

use super::{AgentCall, AgentMsg, AgentReply, Input, app_at_work, path};
use crate::app::agent::{ApprovalAnswer, Origin};
use crate::app::command::{CommandArgs, CommandRequest};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

const PID: u32 = 4242;

fn color(file: &str, color: &str) -> Value {
    json!({"document": path(file).display().to_string(), "at": [5, 0], "color": color})
}

fn net_colors(app: &Signex, file: &str) -> usize {
    app.document_state.engines[&path(file)]
        .document()
        .net_colors
        .len()
}

/// The app at work in Manual mode, so an edit waits for the person.
fn manual() -> Signex {
    let mut app = app_at_work();
    app.agent.permission.project_modes.clear();
    app
}

/// Send `color_net` on `file` from process 4242; the reply waits here.
fn ask_color(app: &mut Signex, file: &str) -> oneshot::Receiver<String> {
    let token = app.agent.token().expect("a token").as_str().to_string();
    let text = json!({"token": token, "id": "color_net", "args": color(file, "#336699")});
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(PID),
        input: Input::Line(text.to_string()),
        reply,
    };
    let _task = app.update(Message::Agent(AgentMsg::Request(call)));
    answer
}

fn the_ticket(app: &Signex) -> u64 {
    *app.agent
        .permission
        .pending
        .keys()
        .next()
        .expect("a request waits")
}

fn read(answer: &mut oneshot::Receiver<String>) -> Value {
    let line = answer.try_recv().expect("sent").expect("answered");
    serde_json::from_str(&line).expect("a reply is JSON")
}

fn refused_by(reply: &Value, rule: RuleId) {
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains(rule.name()), "{reason}");
}

/// The project's file, the footprint the fixture's requests hash.
fn project(app: &Signex) -> std::path::PathBuf {
    app.document_state.projects[0].path.clone()
}

/// `color_net` on `b.snxsch` as the agent sent it, with `color` instead.
fn color_request(color: &str) -> CommandRequest {
    let command = AppCommandId::new("color_net").expect("an id");
    let document = format!("document={}", path("b.snxsch").display());
    let color = format!("color={color}");
    let operands = ["at=5,0", color.as_str(), document.as_str()];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands");
    CommandRequest::new(command, args)
}

/// D7: a whole-project command's ticket goes stale when any document of its
/// project changes while it waits; the person's Allow then runs nothing.
#[test]
fn a_ticket_goes_stale_when_any_document_of_the_project_changes() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    // The person edits the other sheet of the project meanwhile.
    let junction = signex_types::schematic::Junction {
        uuid: uuid::Uuid::now_v7(),
        position: signex_types::schematic::Point::new(1.0, 1.0),
        ..Default::default()
    };
    app.document_state
        .engines
        .get_mut(&path("a.snxsch"))
        .expect("a is open")
        .execute(signex_engine::Command::PlaceJunction { junction })
        .expect("an edit meanwhile");
    let _task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));
    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// D7: an answered ticket used once cannot be used again.
#[test]
fn a_replayed_ticket_is_refused() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let request = app.agent.permission.pending[&ticket].request.clone();
    let _task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));
    assert_eq!(read(&mut answer)["status"], "ran");
    let painted = net_colors(&app, "b.snxsch");

    let project = Some(project(&app));
    let _task = app.run_after_approval(ticket, request, project, Origin::agent(Some(PID)));
    let replayed = app
        .take_finished_edit(ticket)
        .expect("the replay is answered");
    let reason = format!("{replayed:?}");
    assert!(reason.contains(RuleId::ConsentUsed.name()), "{reason}");
    assert_eq!(net_colors(&app, "b.snxsch"), painted, "nothing ran again");
}

/// D7: a ticket answered for one request does not let an edited one run.
#[test]
fn an_edited_request_on_an_answered_ticket_is_refused() {
    let mut app = manual();
    let mut answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let person = app.window_subject();
    let answered = app.document_state.record_answer(ticket, &person, true);
    assert_eq!(answered, Ok(()));

    let project = Some(project(&app));
    let edited = color_request("#000000");
    let _task = app.run_after_approval(ticket, edited, project, Origin::agent(Some(PID)));
    refused_by(&read(&mut answer), RuleId::ConsentStale);
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// D7: an answer is recorded only from a `Person`-stamped `answer` call.
#[test]
fn an_agent_cannot_answer_its_own_ask() {
    let mut app = manual();
    let _answer = ask_color(&mut app, "b.snxsch");
    let ticket = the_ticket(&app);
    let agent = app.agent_subject();
    let answered = app.document_state.record_answer(ticket, &agent, true);
    assert_eq!(answered, Err(RuleId::PersonOnly));
    assert_eq!(app.agent.permission.pending.len(), 1, "it still waits");
}
