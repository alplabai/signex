//! #2274 (Caner, 2026-11-27): the agent channel's permission modes. The
//! person picks the mode (Manual unless they pick another); an edit or a
//! write that the mode asks about waits for the person's answer on the
//! approval line, and a read always runs. The fixture is the channel's own
//! with the project's mode set per test.

use futures::{FutureExt, StreamExt, stream};
use iced::advanced::subscription::{Recipe, into_recipes};
use iced::futures::channel::oneshot;
use serde_json::{Value, json};

use super::{AgentCall, AgentMsg, AgentReply, Input, app_at_work, app_in, call_as, line, path};
use crate::app::agent::ApprovalAnswer;
use crate::app::agent::journal::tests_support::sink_read;
use crate::app::agent::journal::{AccessEntry, Journal, Report};
use crate::app::{Message, Signex};
use crate::io_ports::Clock;
use crate::keymap::permission::AgentPermissionMode as Mode;
use crate::task_driver::TaskDriver;

const PID: u32 = 7811;

fn doc(file: &str) -> String {
    path(file).display().to_string()
}

fn color(file: &str) -> Value {
    json!({"document": doc(file), "at": [5, 0], "color": "#336699"})
}

fn net_colors(app: &Signex, file: &str) -> usize {
    app.document_state.engines[&path(file)]
        .document()
        .net_colors
        .len()
}

fn undo_position(app: &Signex, file: &str) -> usize {
    app.document_state.engines[&path(file)].undo_position()
}

/// The channel's fixture with the project's mode set to `mode`.
fn app_in_mode(mode: Mode) -> Signex {
    let mut app = app_at_work();
    let project = app.document_state.projects[0].path.clone();
    app.agent.permission.project_modes.insert(project, mode);
    app
}

/// A request sent and not answered yet, perhaps; where its reply arrives.
struct Sent(oneshot::Receiver<String>);

impl Sent {
    /// The reply, once the app sent it.
    fn reply(&mut self) -> Option<Value> {
        let line = self.0.try_recv().ok().flatten()?;
        Some(serde_json::from_str(&line).expect("a reply is JSON"))
    }
}

/// Send `text` as process `pid`; the task it left is the app's to run.
fn send_line(app: &mut Signex, pid: u32, text: String) -> (Sent, iced::Task<Message>) {
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(pid),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    (Sent(answer), task)
}

fn send(app: &mut Signex, pid: u32, id: &str, args: Value) -> Sent {
    let text = line(app, id, args);
    send_line(app, pid, text).0
}

fn waiting_ticket(app: &Signex) -> u64 {
    *app.agent
        .permission
        .pending
        .keys()
        .next()
        .expect("a request waits")
}

fn answer(app: &mut Signex, answer: ApprovalAnswer) -> iced::Task<Message> {
    let ticket = waiting_ticket(app);
    app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer,
    }))
}

/// The answer guard's time passes, as its subscription reports it.
fn guard_passes(app: &mut Signex) {
    if let Some(guard) = app.agent.permission.answer_guard.on() {
        let _ = app.update(Message::Agent(AgentMsg::AnswerGuardEnded { guard }));
    }
}

/// #3320 (Caner, 2026-12-06): after an answer, an answer to the next
/// request within 400 ms (the second click of a double-click on Allow) does
/// nothing; once the guard's time passed the answer counts, and the request,
/// whose project the first one changed, is refused as stale (ADR-0008 D7).
/// An older guard's end leaves a newer one on.
#[test]
fn a_second_click_within_the_guard_does_not_answer_the_next_request() {
    let mut app = app_in_mode(Mode::Manual);
    let mut first = send(&mut app, PID, "color_net", color("b.snxsch"));
    let mut second = send(&mut app, PID, "color_net", color("a.snxsch"));
    assert_eq!(app.agent.permission.pending.len(), 2);
    let _ = answer(&mut app, ApprovalAnswer::Allow);
    assert_eq!(first.reply().expect("the first ran")["status"], "ran");
    let guard = app
        .agent
        .permission
        .answer_guard
        .on()
        .expect("the guard is on");

    let _ = answer(&mut app, ApprovalAnswer::Allow);
    assert!(
        second.reply().is_none(),
        "the second click answered nothing"
    );
    assert_eq!(net_colors(&app, "a.snxsch"), 0);
    assert_eq!(app.agent.permission.pending.len(), 1, "it still waits");

    let _ = app.update(Message::Agent(AgentMsg::AnswerGuardEnded {
        guard: guard.wrapping_sub(1),
    }));
    assert_eq!(
        app.agent.permission.answer_guard.on(),
        Some(guard),
        "an older guard's end leaves this one on"
    );
    guard_passes(&mut app);
    assert!(app.agent.permission.answer_guard.on().is_none());
    let _ = answer(&mut app, ApprovalAnswer::Allow);
    // ADR-0008 D7 l.237: the first request changed a project document, so the
    // second one's whole-project consent ticket is stale when it is answered.
    let refused = second.reply().expect("answered now");
    assert_eq!(refused["status"], "refused", "{refused}");
    let reason = refused["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("consent-stale"), "{reason}");
}

/// A project the person never set a mode for is Manual: its agent's edit
/// waits for them.
#[test]
fn a_project_with_no_mode_set_is_manual() {
    let mut app = app_at_work();
    app.agent.permission.project_modes.clear();
    let project = app.document_state.projects[0].path.clone();
    assert_eq!(app.agent.permission.project_mode(&project), Mode::Manual);
    let mut sent = send(&mut app, PID, "color_net", color("b.snxsch"));
    assert!(sent.reply().is_none(), "the edit waits");
    assert_eq!(app.agent.permission.pending.len(), 1);
}

/// Manual: the edit waits with nothing changed; Allow runs it as one undo
/// step and answers it.
#[test]
fn an_edit_in_manual_waits_and_allow_runs_it_as_one_undo_step() {
    let mut app = app_in_mode(Mode::Manual);
    let depth = undo_position(&app, "b.snxsch");
    let mut sent = send(&mut app, PID, "color_net", color("b.snxsch"));
    assert!(sent.reply().is_none(), "it waits for the person");
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran yet");

    let _ = answer(&mut app, ApprovalAnswer::Allow);

    let reply = sent.reply().expect("answered on Allow");
    assert_eq!(reply["status"], "ran", "{reply}");
    assert!(net_colors(&app, "b.snxsch") > 0);
    assert_eq!(undo_position(&app, "b.snxsch"), depth + 1, "one step");
    assert!(app.agent.permission.pending.is_empty());
}

/// Deny refuses the request, saying so, with nothing changed.
#[test]
fn deny_refuses_the_request_with_nothing_changed() {
    let mut app = app_in_mode(Mode::Manual);
    let depth = undo_position(&app, "b.snxsch");
    let mut sent = send(&mut app, PID, "color_net", color("b.snxsch"));

    let _ = answer(&mut app, ApprovalAnswer::Deny);

    let reply = sent.reply().expect("answered on Deny");
    assert_eq!(reply["status"], "refused", "{reply}");
    let why = reply["reason"].as_str().unwrap_or_default();
    assert!(
        why.contains("denied") && why.contains("Nothing changed"),
        "{why}"
    );
    assert_eq!(net_colors(&app, "b.snxsch"), 0);
    assert_eq!(undo_position(&app, "b.snxsch"), depth);
}

/// Allow for this session lets the connection's next edit through at once;
/// another process still asks.
#[test]
fn allow_for_this_session_lets_the_next_edit_of_that_connection_through() {
    let mut app = app_in_mode(Mode::Manual);
    let mut first = send(&mut app, PID, "color_net", color("b.snxsch"));
    let _ = answer(&mut app, ApprovalAnswer::AllowForSession);
    assert_eq!(first.reply().expect("answered")["status"], "ran");

    let second = call_as(&mut app, PID, "color_net", color("a.snxsch"));
    assert_eq!(second["status"], "ran", "{second}");
    assert!(net_colors(&app, "a.snxsch") > 0);

    let mut other = send(&mut app, PID + 1, "color_net", color("a.snxsch"));
    assert!(other.reply().is_none(), "another process asks");
}

/// A request nobody answers is refused when its time is up, with nothing
/// changed; a late answer does nothing.
#[test]
fn a_waiting_request_is_refused_after_the_timeout() {
    let mut app = app_in_mode(Mode::Manual);
    let mut sent = send(&mut app, PID, "color_net", color("b.snxsch"));
    let ticket = waiting_ticket(&app);

    let _ = app.update(Message::Agent(AgentMsg::ApprovalTimedOut { ticket }));

    let reply = sent.reply().expect("answered at the timeout");
    assert_eq!(reply["status"], "refused", "{reply}");
    let why = reply["reason"].as_str().unwrap_or_default();
    assert!(why.contains("within 60 s"), "{why}");
    let late = ApprovalAnswer::Allow;
    let _ = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: late,
    }));
    assert_eq!(net_colors(&app, "b.snxsch"), 0, "nothing ran");
}

/// The agent cannot raise its mode: a request that names a looser mode
/// still meets the person's, a stricter one applies, and no catalog command
/// sets a mode.
#[test]
fn the_agent_cannot_raise_its_mode() {
    let mut app = app_in_mode(Mode::Manual);
    let mut request: Value =
        serde_json::from_str(&line(&app, "color_net", color("b.snxsch"))).unwrap();
    request["mode"] = json!("full-auto");
    let (mut sent, _task) = send_line(&mut app, PID, request.to_string());
    assert!(sent.reply().is_none(), "Manual still asks");

    let mut app = app_in_mode(Mode::FullAuto);
    let mut request: Value =
        serde_json::from_str(&line(&app, "color_net", color("b.snxsch"))).unwrap();
    request["mode"] = json!("plan");
    let (mut sent, _task) = send_line(&mut app, PID, request.to_string());
    let reply = sent.reply().expect("refused at once");
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(net_colors(&app, "b.snxsch"), 0);

    for id in crate::command::catalog::all_command_ids() {
        assert!(
            !id.contains("permission") && !id.contains("agent_mode"),
            "`{id}` would let an agent change its mode"
        );
    }
}

/// Plan refuses an edit with nothing changed; a read still answers.
#[test]
fn plan_refuses_edits_and_answers_reads() {
    let mut app = app_in_mode(Mode::Plan);
    let reply = call_as(&mut app, PID, "color_net", color("b.snxsch"));
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(
        reply["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("Plan"),
        "{reply}"
    );
    assert_eq!(net_colors(&app, "b.snxsch"), 0);
    let read = call_as(&mut app, PID, "list_documents", json!({}));
    assert_eq!(read["status"], "answered", "{read}");
}

/// #3684: a request parked in Manual meets the mode again when the person
/// allows it. Set to Plan meanwhile, it is refused as a new request would be,
/// with no undo step.
#[test]
fn an_approved_request_is_refused_when_the_mode_became_plan_meanwhile() {
    let mut app = app_in_mode(Mode::Manual);
    let depth = undo_position(&app, "b.snxsch");
    let mut sent = send(&mut app, PID, "color_net", color("b.snxsch"));
    assert!(sent.reply().is_none(), "it waits for the person");
    let project = app.document_state.projects[0].path.clone();
    app.agent
        .permission
        .project_modes
        .insert(project, Mode::Plan);

    let _ = answer(&mut app, ApprovalAnswer::Allow);

    let reply = sent.reply().expect("answered on Allow");
    assert_eq!(reply["status"], "refused", "{reply}");
    let fresh = call_as(&mut app, PID, "color_net", color("b.snxsch"));
    assert_eq!(reply["reason"], fresh["reason"], "as a new request is");
    assert_eq!(net_colors(&app, "b.snxsch"), 0);
    assert_eq!(undo_position(&app, "b.snxsch"), depth, "no undo step");
}

/// Auto-edit runs an edit at once and asks before a save.
#[test]
fn auto_edit_runs_edits_and_asks_before_a_save() {
    let mut app = app_in_mode(Mode::AutoEdit);
    let edit = call_as(&mut app, PID, "color_net", color("b.snxsch"));
    assert_eq!(edit["status"], "ran", "{edit}");

    let args = json!({"document": doc("b.snxsch")});
    let mut save = send(&mut app, PID, "save_document", args);
    assert!(save.reply().is_none(), "the save asks");
    let _ = answer(&mut app, ApprovalAnswer::Deny);
    assert_eq!(save.reply().expect("denied")["status"], "refused");
}

/// A `color_net` request on `file` whose client names itself `client`.
fn color_from(app: &Signex, file: &str, client: Option<&str>) -> String {
    let mut request: Value = serde_json::from_str(&line(app, "color_net", color(file))).unwrap();
    if let Some(client) = client {
        request["client"] = json!(client);
    }
    request.to_string()
}

/// #3301: the mode the person gave a connection stays with it when its
/// client later gives another name, or none, and Preferences lists it once.
#[test]
fn a_connection_keeps_its_mode_when_its_client_renames_itself() {
    let mut app = app_in_mode(Mode::Manual);
    let text = color_from(&app, "b.snxsch", Some("first-name"));
    let (mut first, _task) = send_line(&mut app, PID, text);
    assert!(first.reply().is_none(), "Manual asks");
    let _ = answer(&mut app, ApprovalAnswer::Deny);
    let peer = (Some(PID), Some("first-name".to_string()));
    let _ = app.choose_agent_connection_mode(peer.clone(), Some(Mode::FullAuto));

    for (file, client) in [("a.snxsch", Some("renamed")), ("b.snxsch", None)] {
        let text = color_from(&app, file, client);
        let (mut sent, _task) = send_line(&mut app, PID, text);
        let reply = sent.reply().expect("the connection's Full auto runs it");
        assert_eq!(reply["status"], "ran", "{client:?}: {reply}");
    }
    let peers: Vec<_> = app.agent.permission.peers.keys().cloned().collect();
    assert_eq!(peers, vec![peer]);
}

/// When the connection closes, its session allowances go, and what it left
/// waiting is refused.
#[test]
fn a_closed_connection_drops_its_session_allowances() {
    let mut app = app_in_mode(Mode::Manual);
    let pid = Some(PID);
    let _ = app.update(Message::Agent(AgentMsg::ConnectionOpened { pid }));
    let mut first = send(&mut app, PID, "color_net", color("b.snxsch"));
    let _ = answer(&mut app, ApprovalAnswer::AllowForSession);
    assert_eq!(first.reply().expect("answered")["status"], "ran");
    let mut left = send(&mut app, PID + 1, "color_net", color("a.snxsch"));

    let connection = super::connection(1);
    let _ = app.update(Message::Agent(AgentMsg::ConnectionClosed {
        pid,
        connection,
    }));
    assert!(
        app.agent
            .permission
            .peers
            .keys()
            .all(|(who, _)| *who != pid),
        "its own mode is gone"
    );
    let mut again = send(&mut app, PID, "color_net", color("a.snxsch"));
    assert!(again.reply().is_none(), "a new connection asks again");
    assert!(
        left.reply().is_none(),
        "another process's request still waits"
    );

    let other = Some(PID + 1);
    let _ = app.update(Message::Agent(AgentMsg::ConnectionOpened { pid: other }));
    let connection = super::connection(2);
    let _ = app.update(Message::Agent(AgentMsg::ConnectionClosed {
        pid: other,
        connection,
    }));
    let reply = left.reply().expect("refused when its connection closed");
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(net_colors(&app, "a.snxsch"), 0);
}

/// The person's answers, the timeouts and the mode changes are lines of the
/// project's access journal.
#[test]
fn asks_answers_timeouts_and_mode_changes_are_access_lines() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    crate::app::agent::journal::tests_support::journals_on(&mut app);
    let project = app.document_state.projects[0].path.clone();
    app.agent
        .permission
        .project_modes
        .insert(project.clone(), Mode::Manual);
    let mut driver = TaskDriver::new();
    let doc = dir.path().join("b.snxsch").display().to_string();
    let args = json!({"document": doc, "at": [5, 0], "color": "#336699"});
    for outcome in [
        Some(ApprovalAnswer::Allow),
        Some(ApprovalAnswer::Deny),
        Some(ApprovalAnswer::AllowForSession),
        None,
    ] {
        let text = line(&app, "color_net", args.clone());
        let pid = if outcome == Some(ApprovalAnswer::AllowForSession) {
            PID + 2
        } else {
            PID
        };
        let (_sent, task) = send_line(&mut app, pid, text);
        driver.settle(&mut app, task).unwrap();
        let ticket = waiting_ticket(&app);
        let message = match outcome {
            Some(answer) => AgentMsg::ApprovalAnswered { ticket, answer },
            None => AgentMsg::ApprovalTimedOut { ticket },
        };
        let task = app.update(Message::Agent(message));
        driver.settle(&mut app, task).unwrap();
        // The person answers the next request after the 400 ms guard (#3320).
        guard_passes(&mut app);
    }
    app.ui_state.preferences_pages.agent_mode = app.agent_mode_draft();
    if let Some(draft) = app.ui_state.preferences_pages.agent_mode.as_mut() {
        draft.draft = Mode::AutoEdit;
    }
    let task = app.commit_agent_mode_draft().expect("the mode changed");
    driver.settle(&mut app, task).unwrap();
    assert_eq!(app.agent.permission.project_mode(&project), Mode::AutoEdit);

    let access = dir.path().join(".signex").join(Journal::Access.file_name());
    let report: Report<AccessEntry> = sink_read(&access).unwrap();
    let events: Vec<&str> = report.entries.iter().map(|e| e.event.as_str()).collect();
    for event in [
        "approval_asked",
        "approved",
        "denied",
        "approved_for_session",
        "approval_timed_out",
        "mode",
    ] {
        assert!(events.contains(&event), "no `{event}` line: {events:?}");
    }
    let approved = report.entries.iter().find(|e| e.event == "approved");
    let approved = approved.expect("an approved line");
    assert_eq!(approved.pid, Some(PID));
    assert!(
        approved
            .reason
            .as_deref()
            .is_some_and(|what| what.starts_with("color_net ")),
        "{approved:?}"
    );
    let mode = report.entries.iter().find(|e| e.event == "mode");
    assert_eq!(mode.and_then(|e| e.reason.as_deref()), Some("auto-edit"));
}

/// The Preferences draft of the project's mode starts at its saved mode and
/// dots the General page once it differs.
#[test]
fn the_mode_draft_belongs_to_the_general_page() {
    use crate::app::PreferencesMsg;
    use crate::preferences::{PrefMsg, PrefNav};
    let mut app = app_in_mode(Mode::AutoEdit);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let draft = app.ui_state.preferences_pages.agent_mode.clone();
    let draft = draft.expect("the project in view has a mode");
    assert_eq!((draft.saved, draft.draft), (Mode::AutoEdit, Mode::AutoEdit));
    assert!(app.ui_state.preferences_pages.dirty_pages.is_empty());

    let picked = PrefMsg::DraftAgentPermissionMode(Mode::Plan);
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(picked)));

    assert_eq!(
        app.ui_state.preferences_pages.dirty_pages,
        [PrefNav::General]
    );
    let project = app.document_state.projects[0].path.clone();
    assert_eq!(
        app.agent.permission.project_mode(&project),
        Mode::AutoEdit,
        "a draft is not the mode until Save"
    );
}

/// The messages of the approval timers whose wait is already over, each
/// polled once inside a runtime.
fn timers_ended_at_once(app: &Signex) -> Vec<Message> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let _inside = runtime.enter();
    let timers: Vec<Box<dyn Recipe<Output = Message>>> = into_recipes(app.approval_timers());
    timers
        .into_iter()
        .filter_map(|timer| {
            let mut ended = timer.stream(stream::empty().boxed());
            ended.next().now_or_never().flatten()
        })
        .collect()
}

/// An app on `clock` with one request waiting and the answer guard on:
/// both approval timers run. Returns the guard and the waiting ticket.
fn app_with_both_timers(clock: Clock) -> (Signex, u64, u64) {
    let mut app = app_in_mode(Mode::Manual);
    app.ui_state.io.clock = clock;
    let _first = send(&mut app, PID, "color_net", color("b.snxsch"));
    let _second = send(&mut app, PID, "color_net", color("a.snxsch"));
    let _ = answer(&mut app, ApprovalAnswer::Allow);
    let guard = app
        .agent
        .permission
        .answer_guard
        .on()
        .expect("the guard is on");
    let ticket = waiting_ticket(&app);
    (app, guard, ticket)
}

/// #3619: the answer guard and the 60 s approval timeout wait on the clock
/// port, so a test's fixed clock ends both at once, without real waiting.
#[test]
fn a_fixed_clock_ends_the_answer_guard_and_the_approval_timeout_at_once() {
    let (app, guard, ticket) = app_with_both_timers(Clock::Fixed(chrono::Local::now()));
    let ended = timers_ended_at_once(&app);
    assert!(
        ended.iter().any(|message| matches!(
            message,
            Message::Agent(AgentMsg::AnswerGuardEnded { guard: g }) if *g == guard
        )),
        "the answer guard ended at once"
    );
    assert!(
        ended.iter().any(|message| matches!(
            message,
            Message::Agent(AgentMsg::ApprovalTimedOut { ticket: t }) if *t == ticket
        )),
        "the approval timeout ended at once"
    );
}

/// #3619: on the system clock both timers still wait their real time.
#[test]
fn the_system_clock_keeps_both_approval_timers_waiting() {
    let (app, _guard, _ticket) = app_with_both_timers(Clock::System);
    assert_eq!(into_recipes(app.approval_timers()).len(), 2, "two timers");
    assert!(
        timers_ended_at_once(&app).is_empty(),
        "no timer ended at once"
    );
}
