//! #3701: the work a request left waiting belongs to its connection. When the
//! connection closes, the work is marked closed and the gate turns it away;
//! it is never read as a headless run's, and no process that later takes the
//! same pid and client name decides it. Keyed on the connection id, not on
//! (pid, client).

use std::path::{Path, PathBuf};

use iced::futures::channel::oneshot;
use serde_json::{Value, json};

use super::{AgentCall, AgentMsg, AgentReply, Input, app_at_work, app_in, connection, line, path};
use crate::app::agent::{ApprovalAnswer, ConnectionId};
use crate::app::{Message, Signex};
use crate::keymap::permission::AgentPermissionMode as Mode;
use crate::task_driver::TaskDriver;

const CHILD_FILE: &str = "child.snxsch";

fn b(dir: &Path) -> PathBuf {
    dir.join("b.snxsch")
}

/// `b.snxsch`'s revision and whether it holds the child sheet.
fn sheet_state(app: &Signex, dir: &Path) -> (u64, bool) {
    let engine = &app.document_state.engines[&b(dir)];
    let child = (engine.document().child_sheets.iter()).any(|c| c.filename == CHILD_FILE);
    (engine.revision(), child)
}

/// Send `text` as process `pid` on `connection`.
fn send_on(
    app: &mut Signex,
    pid: u32,
    connection: ConnectionId,
    text: String,
) -> (oneshot::Receiver<String>, iced::Task<Message>) {
    let (reply, answer) = AgentReply::channel_on(connection);
    let call = AgentCall {
        pid: Some(pid),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    (answer, task)
}

/// An `apply_edits` on `b.snxsch` placing a sheet symbol, whose link check
/// reads the disk, so it waits for its reads; the project is in Auto-edit,
/// which lets it in.
fn send_reading_edit(
    app: &mut Signex,
    dir: &Path,
    pid: u32,
    connection: ConnectionId,
) -> (oneshot::Receiver<String>, iced::Task<Message>) {
    let project = dir.join("P.snxprj");
    app.agent
        .permission
        .project_modes
        .insert(project, Mode::AutoEdit);
    let revision = app.document_state.engines[&b(dir)].revision();
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": CHILD_FILE
    }}]);
    let args = json!({"document": b(dir).display().to_string(), "expect_revision": revision, "edits": edits});
    let text = line(app, "apply_edits", args);
    send_on(app, pid, connection, text)
}

fn closed(app: &mut Signex, pid: u32, connection: ConnectionId) {
    let pid = Some(pid);
    let _ = app.update(Message::Agent(AgentMsg::ConnectionClosed {
        pid,
        connection,
    }));
}

fn opened(app: &mut Signex, pid: u32) {
    let pid = Some(pid);
    let _ = app.update(Message::Agent(AgentMsg::ConnectionOpened { pid }));
}

/// The one ticket a request waits on.
fn waiting_ticket(app: &Signex) -> u64 {
    let tickets: Vec<u64> = app.agent.waiting.keys().copied().collect();
    assert_eq!(tickets.len(), 1, "one request waits: {tickets:?}");
    tickets[0]
}

fn reply_of(answer: &mut oneshot::Receiver<String>) -> Option<Value> {
    let line = answer.try_recv().ok().flatten()?;
    Some(serde_json::from_str(&line).expect("a reply is JSON"))
}

/// The edit's connection closes while its reads run; a new process then
/// takes the same pid and client name and is given Full auto. When the reads
/// land the edit is turned away with nothing changed, and its outcome is not
/// kept as a headless run's.
#[test]
fn a_waiting_edit_whose_connection_closed_is_turned_away_when_its_reads_land() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    let before = sheet_state(&app, dir.path());
    let pid = 4371;
    opened(&mut app, pid);
    let (mut answer, task) = send_reading_edit(&mut app, dir.path(), pid, connection(1));
    let ticket = waiting_ticket(&app);

    closed(&mut app, pid, connection(1));
    assert!(
        app.agent.waiting.get(&ticket).is_some_and(|w| w.closed),
        "the closed connection's work stays, marked closed"
    );
    // A new process with the same pid, and a mode the person gave it.
    opened(&mut app, pid);
    let peer = app.agent.waiting[&ticket].peer.clone();
    app.note_agent_peer(peer.clone());
    let _ = app.choose_agent_connection_mode(peer, Some(Mode::FullAuto));

    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the reads land");

    let reply = reply_of(&mut answer).expect("answered");
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(
        reply["reason"]
            .as_str()
            .is_some_and(|why| why.contains("the connection that sent it closed")),
        "{reply}"
    );
    assert_eq!(sheet_state(&app, dir.path()), before, "nothing changed");
    assert!(
        app.agent.waiting.is_empty(),
        "{:?}",
        app.agent.waiting.keys()
    );
    assert!(
        app.take_finished_edit(ticket).is_none(),
        "never kept as a headless run's outcome"
    );
}

/// Control: another connection of the same process closing does not close
/// this one's work; the edit runs when its reads land.
#[test]
fn another_connection_of_the_same_process_closing_leaves_the_edit_to_run() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    let pid = 4372;
    opened(&mut app, pid);
    opened(&mut app, pid);
    let (mut answer, task) = send_reading_edit(&mut app, dir.path(), pid, connection(1));

    closed(&mut app, pid, connection(2));
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the reads land");

    let reply = reply_of(&mut answer).expect("answered");
    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(sheet_state(&app, dir.path()).1, "the edit ran");
}

fn color_on(app: &mut Signex, pid: u32, connection: ConnectionId) -> oneshot::Receiver<String> {
    let doc = path("b.snxsch").display().to_string();
    let args = json!({"document": doc, "at": [5, 0], "color": "#336699"});
    let text = line(app, "color_net", args);
    send_on(app, pid, connection, text).0
}

fn manual_app() -> Signex {
    let mut app = app_at_work();
    let project = app.document_state.projects[0].path.clone();
    (app.agent.permission.project_modes).insert(project, Mode::Manual);
    app
}

/// A request waiting for the person's answer is refused as soon as its
/// connection closes, even while another connection of its process stays
/// open; an answer given after that runs nothing.
#[test]
fn a_request_waiting_for_the_person_is_refused_when_its_connection_closes() {
    let mut app = manual_app();
    let colors = |app: &Signex| {
        let engine = &app.document_state.engines[&path("b.snxsch")];
        engine.document().net_colors.len()
    };
    let before = colors(&app);
    let pid = 4373;
    opened(&mut app, pid);
    opened(&mut app, pid);
    let mut answer = color_on(&mut app, pid, connection(1));
    let ticket = waiting_ticket(&app);
    assert!(reply_of(&mut answer).is_none(), "it waits for the person");

    closed(&mut app, pid, connection(1));

    let reply = reply_of(&mut answer).expect("refused when its connection closed");
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(app.agent.permission.pending.is_empty());
    assert!(app.agent.waiting.is_empty());
    let _ = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));
    assert_eq!(colors(&app), before, "nothing ran");
}

/// Control: another connection of its process closing leaves it waiting.
#[test]
fn a_request_waiting_for_the_person_still_waits_when_another_connection_closes() {
    let mut app = manual_app();
    let pid = 4374;
    opened(&mut app, pid);
    opened(&mut app, pid);
    let mut answer = color_on(&mut app, pid, connection(1));

    closed(&mut app, pid, connection(2));

    assert!(reply_of(&mut answer).is_none(), "it still waits");
    assert_eq!(app.agent.permission.pending.len(), 1);
}
