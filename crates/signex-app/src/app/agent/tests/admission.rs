//! ADR-0008 D3, D6, D9 (SS-0b part 1, #3720) on the agent socket: a core with
//! no ceiling refuses a request with `no-ceiling` and nothing runs, owed work
//! meets the subject step again when it lands, and nothing in a request makes
//! it the person.

use serde_json::{Value, json};

use super::{
    AgentCall, AgentMsg, AgentReply, Input, app_at_work, app_in, call, call_pending, path,
    revision, settle_pending,
};
use crate::app::agent::ApprovalAnswer;
use crate::app::{Message, Signex};

fn color_b() -> Value {
    json!({"document": path("b.snxsch").display().to_string(), "at": [5, 0], "color": "#336699"})
}

fn refused_with_no_ceiling(reply: &Value) {
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("no-ceiling"), "{reason}");
}

/// Send `text` from process 4242; the reply waits in the receiver.
fn send(app: &mut Signex, text: String) -> iced::futures::channel::oneshot::Receiver<String> {
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4242),
        input: Input::Line(text),
        reply,
    };
    let _task = app.update(Message::Agent(AgentMsg::Request(call)));
    answer
}

#[test]
fn an_agent_request_to_a_core_with_no_ceiling_is_refused_with_no_ceiling() {
    let mut app = app_at_work();
    app.document_state.admission.forget_membership();
    let before = revision(&app, "b.snxsch");
    let refused = call(&mut app, "color_net", color_b());
    refused_with_no_ceiling(&refused);
    assert_eq!(refused["changed"], json!([]), "nothing ran");
    assert_eq!(revision(&app, "b.snxsch"), before);
}

/// D7 (part 2): the agent's mode is part of admission and deny overrides, so
/// a request the subject step denies is refused at once and never waits for
/// the person's answer first (Manual asks before an edit).
#[test]
fn a_request_the_subject_step_denies_is_never_parked_for_an_ask() {
    let mut app = app_at_work();
    app.agent.permission.project_modes.clear();
    app.document_state.admission.forget_membership();
    let refused = call(&mut app, "color_net", color_b());
    refused_with_no_ceiling(&refused);
    assert!(app.agent.permission.pending.is_empty(), "nothing waits");
}

#[test]
fn the_same_request_runs_on_a_core_booted_with_the_unrestricted_ceiling() {
    let mut app = app_at_work();
    let ran = call(&mut app, "color_net", color_b());
    assert_eq!(ran["status"], "ran", "{ran}");
}

/// A person of their own, the one member, with every capability group and
/// the session-wide flag as `session_wide` says. A membership never names
/// the default id `unrestricted()` boots with (D6).
fn with_session_wide(app: &mut Signex, session_wide: bool) {
    use signex_commands::admission::{Ceiling, Membership};
    use signex_commands::capability::Capability;
    use signex_commands::permission::AgentPermissionMode;
    let ceiling = Ceiling {
        project_read: true,
        capabilities: Capability::ALL.into_iter().collect(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide,
    };
    let person = signex_io::ActorId::opaque("member-a").expect("an opaque id");
    app.configured_person = person.clone();
    let membership = Membership::new([(person, ceiling)]).expect("one member");
    app.document_state.admission = crate::app::core::ports::admission::Admission::new(
        membership,
        app.document_state.admission.confine().clone(),
    )
    .0;
}

/// An `apply_edits` call on `b.snxsch` whose one edit places a No ERC
/// directive, a session-wide command (D13).
fn no_erc_list(app: &Signex) -> Value {
    json!({
        "document": path("b.snxsch").display().to_string(),
        "expect_revision": revision(app, "b.snxsch"),
        "edits": [{"id": "place_no_erc", "args": {"at": "50,50"}}],
    })
}

/// D7, D13: each edit of a list is admitted as a command of its own, so a
/// session-wide edit in a list needs the session-wide flag like the command
/// itself; refused, the list changes nothing.
#[test]
fn an_edit_list_carrying_a_session_wide_edit_needs_the_flag() {
    let mut app = app_at_work();
    with_session_wide(&mut app, false);
    let before = revision(&app, "b.snxsch");
    let args = no_erc_list(&app);

    let reply = call(&mut app, "apply_edits", args);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("session-wide"), "{reason}");
    assert_eq!(revision(&app, "b.snxsch"), before);
}

/// Control: with the flag the same list runs.
#[test]
fn an_edit_list_carrying_a_session_wide_edit_runs_with_the_flag() {
    let mut app = app_at_work();
    with_session_wide(&mut app, true);
    let before = revision(&app, "b.snxsch");
    let args = no_erc_list(&app);

    let reply = call(&mut app, "apply_edits", args);

    assert_ne!(reply["status"], "refused", "{reply}");
    assert!(revision(&app, "b.snxsch") > before);
}

/// D3: the socket stamps an agent acting for the configurator's person,
/// whatever the client calls itself and whatever mode it claims. The
/// request parks for the person's answer (Manual), so its stamp is kept.
#[test]
fn request_content_never_makes_a_socket_request_the_person() {
    let mut app = app_at_work();
    app.agent.permission.project_modes.clear();
    let token = app.agent.token().expect("a token").as_str().to_string();
    for client in ["person", "window", "signex"] {
        let text = json!({
            "token": token, "id": "color_net", "args": color_b(),
            "client": client, "mode": "full-auto",
        })
        .to_string();
        let _answer = send(&mut app, text);
    }
    assert_eq!(app.agent.waiting.len(), 3, "each request waits");
    for waiting in app.agent.waiting.values() {
        assert_eq!(waiting.subject, app.agent_subject());
    }
}

/// D9: an edit that waits for its reads meets the subject step again when
/// they land; the core lost its ceiling meanwhile, so it is refused and
/// changes nothing.
#[test]
fn an_edit_waiting_for_its_reads_is_refused_with_no_ceiling_when_they_land() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    let b = dir.path().join("b.snxsch");
    let started = app.document_state.engines[&b].revision();
    // The link check of a sheet symbol's file is read off the UI thread.
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": "child.snxsch"
    }}]);
    let args = json!({
        "document": b.display().to_string(),
        "expect_revision": started,
        "edits": edits,
    });
    let pending = call_pending(&mut app, "apply_edits", args);
    assert_eq!(app.agent.waiting.len(), 1, "it waits for its reads");

    app.document_state.admission.forget_membership();
    let reply = settle_pending(&mut app, pending);

    refused_with_no_ceiling(&reply);
    assert_eq!(app.document_state.engines[&b].revision(), started);
}

/// D9: a request the person allowed meets the subject step again before it
/// runs; with no ceiling by then it is refused.
#[test]
fn an_allowed_request_is_refused_with_no_ceiling_when_the_ceiling_went_meanwhile() {
    let mut app = app_at_work();
    app.agent.permission.project_modes.clear();
    let token = app.agent.token().expect("a token").as_str().to_string();
    let text = json!({"token": token, "id": "color_net", "args": color_b()}).to_string();
    let mut answer = send(&mut app, text);
    let ticket = *app
        .agent
        .permission
        .pending
        .keys()
        .next()
        .expect("it waits for the person");
    let before = revision(&app, "b.snxsch");
    // The person's answer is recorded (ADR-0008 D7), then the ceiling goes.
    let person = app.window_subject();
    let answered = app.document_state.record_answer(ticket, &person, true);
    assert_eq!(answered, Ok(()));
    let request = app.agent.permission.pending[&ticket].request.clone();

    app.document_state.admission.forget_membership();
    let project = Some(app.document_state.projects[0].path.clone());
    let origin = crate::app::agent::Origin::agent(Some(4242));
    let _task = app.run_after_approval(ticket, request, project, origin);

    let reply = answer.try_recv().expect("sent").expect("answered");
    let reply: Value = serde_json::from_str(&reply).expect("JSON");
    refused_with_no_ceiling(&reply);
    assert_eq!(revision(&app, "b.snxsch"), before);
}

/// D6, D7 (part 3): with no ceiling the person's answer is itself denied,
/// like any call: nothing is recorded, nothing runs, and the request still
/// waits for an answer that can be recorded.
#[test]
fn an_answer_given_with_no_ceiling_is_denied_and_the_request_still_waits() {
    let mut app = app_at_work();
    app.agent.permission.project_modes.clear();
    let token = app.agent.token().expect("a token").as_str().to_string();
    let text = json!({"token": token, "id": "color_net", "args": color_b()}).to_string();
    let mut answer = send(&mut app, text);
    let ticket = *app
        .agent
        .permission
        .pending
        .keys()
        .next()
        .expect("it waits for the person");
    let before = revision(&app, "b.snxsch");

    app.document_state.admission.forget_membership();
    let mark = crate::diagnostics::newest_entry_id();
    let _task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));

    assert_eq!(answer.try_recv().expect("kept"), None, "no reply yet");
    assert!(
        app.agent.permission.pending.contains_key(&ticket),
        "it waits"
    );
    let said = crate::diagnostics::entries_since(mark).entries;
    // The Messages line is in the person's locale, with isolated arguments.
    let refused = |text: &str| {
        [
            "Your answer to",
            "color_net",
            "was not recorded",
            "no-ceiling",
        ]
        .iter()
        .all(|part| text.contains(part))
    };
    assert!(said.iter().any(|entry| refused(&entry.message)), "{said:?}");
    assert_eq!(revision(&app, "b.snxsch"), before);
}
