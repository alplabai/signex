//! #4338: which project an open board is in follows its tab, so a tab
//! closed or opened while the person is asked can move the board to the
//! other project that lists it. The consent ticket was opened on the
//! project the board was in then; the answered request then runs nowhere
//! and the agent is told to ask again.

use std::path::{Path, PathBuf};

use iced::futures::channel::oneshot;
use serde_json::{Value, json};

use super::{AgentCall, AgentMsg, AgentReply, Input, app_in, line};
use crate::app::agent::ApprovalAnswer;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

const PID: u32 = 4242;

/// The fixture's project P and a second project B, both listing the open
/// board, in Manual mode so a board edit waits for the person.
fn two_projects(dir: &Path) -> (Signex, PathBuf, ProjectId, ProjectId) {
    let mut app = app_in(dir);
    app.agent.permission.project_modes.clear();
    let (board, first, b) = board_in_two_projects(&mut app, dir);
    (app, board, first, b)
}

/// Make the app's project in `dir` list `board.snxpcb`, open a second
/// project B in the same folder listing it too, and open the board's tab.
pub(super) fn board_in_two_projects(
    app: &mut Signex,
    dir: &Path,
) -> (PathBuf, ProjectId, ProjectId) {
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let first = app.document_state.projects[0].id;
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.join("B.snxprj");
    second.data.name = "B".into();
    let b = second.id;
    app.document_state.projects.push(second);
    let board = dir.join("board.snxpcb");
    let empty: signex_types::pcb::PcbBoard =
        serde_json::from_value(json!({ "uuid": uuid::Uuid::from_u128(1) })).expect("a board");
    app.open_pcb_tab(board.clone(), "board".into(), empty);
    (board, first, b)
}

pub(super) fn tab_project(app: &mut Signex, board: &Path, id: Option<ProjectId>) {
    let tab = (app.document_state.tabs.iter_mut())
        .find(|tab| tab.path == board)
        .expect("the board's tab");
    tab.project_id = id;
}

/// The agent adds a line to the board; the reply waits here.
pub(super) fn ask_add_line(app: &mut Signex, board: &Path) -> oneshot::Receiver<String> {
    let args = json!({
        "document": board.display().to_string(), "kind": "line",
        "start": [1, 1], "end": [5, 1], "layer": "TopSilkscreen",
    });
    let text = line(app, "add_board_graphic", args);
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(PID),
        input: Input::Line(text),
        reply,
    };
    let _task = app.update(Message::Agent(AgentMsg::Request(call)));
    answer
}

/// The one request waiting for the person, and the project its ticket was
/// opened on.
pub(super) fn waiting(app: &Signex) -> (u64, Option<PathBuf>) {
    let (ticket, pending) = (app.agent.permission.pending.iter())
        .next()
        .expect("a request waits");
    (*ticket, pending.project.clone())
}

fn allow(app: &mut Signex, ticket: u64) {
    let _task = app.update(Message::Agent(AgentMsg::ApprovalAnswered {
        ticket,
        answer: ApprovalAnswer::Allow,
    }));
}

fn read(answer: &mut oneshot::Receiver<String>) -> Value {
    let line = answer.try_recv().expect("sent").expect("answered");
    serde_json::from_str(&line).expect("a reply is JSON")
}

fn drawings(app: &Signex, board: &Path) -> usize {
    app.document_state
        .pcb_board(board)
        .expect("the board")
        .graphics
        .len()
}

fn refused_as_moved(reply: &Value) {
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("project changed"), "{reason}");
}

/// Asked with the board's tab in B, so the ticket is on B; the tab then
/// leaves B (its project cleared, as a closed tab leaves the board to the
/// first project that lists it). The Allow runs nothing.
#[test]
fn an_answer_is_refused_when_the_tab_left_the_project_it_was_asked_on() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, board, _first, b) = two_projects(dir.path());
    tab_project(&mut app, &board, Some(b));
    let mut answer = ask_add_line(&mut app, &board);
    let (ticket, asked) = waiting(&app);
    assert_eq!(
        asked,
        Some(dir.path().join("B.snxprj")),
        "the ticket is on B"
    );

    tab_project(&mut app, &board, None);
    allow(&mut app, ticket);

    refused_as_moved(&read(&mut answer));
    assert_eq!(drawings(&app, &board), 0, "the board is unchanged");
}

/// The reverse: asked with the board in the first project (its tab in no
/// project), then its tab goes to B, as opening it from B's tree does. The
/// Allow runs nothing.
#[test]
fn an_answer_is_refused_when_the_tab_moved_to_another_project_meanwhile() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, board, _first, b) = two_projects(dir.path());
    tab_project(&mut app, &board, None);
    let mut answer = ask_add_line(&mut app, &board);
    let (ticket, asked) = waiting(&app);
    assert_eq!(
        asked,
        Some(dir.path().join("P.snxprj")),
        "the ticket is on P"
    );

    tab_project(&mut app, &board, Some(b));
    allow(&mut app, ticket);

    refused_as_moved(&read(&mut answer));
    assert_eq!(drawings(&app, &board), 0, "the board is unchanged");
}

/// The tab stays in B: the ticket and the command name B, and the Allow
/// runs the request there.
#[test]
fn an_answer_runs_when_the_board_stayed_in_the_project_it_was_asked_on() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, board, _first, b) = two_projects(dir.path());
    tab_project(&mut app, &board, Some(b));
    let mut answer = ask_add_line(&mut app, &board);
    let (ticket, asked) = waiting(&app);
    assert_eq!(asked, Some(dir.path().join("B.snxprj")));

    allow(&mut app, ticket);

    let reply = read(&mut answer);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(drawings(&app, &board), 1);
}
