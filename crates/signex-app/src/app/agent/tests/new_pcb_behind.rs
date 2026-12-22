//! #4168: a command client makes the project's board with
//! `new_pcb_document behind=true`. The board opens unsaved in a tab behind
//! the person's tab, the answer names it, and nothing is written; without
//! `behind` the channel refuses as before.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::open_route::{has_tab, person_without_tab_strip};
use super::{
    AgentCall, AgentMsg, AgentReply, Input, Pending, app_in, call_pending, settle_pending,
};
use crate::app::{DocumentKey, Message, Signex};

/// The refusal the channel gave `new_pcb_document` before #4168, word for
/// word: the request without `behind=true` still gets it.
const OFF_THE_CHANNEL: &str =
    "`new_pcb_document` does not name a document, so it is not on the agent channel";

/// `new_pcb_document` with `args` from process 4242 as the client `client`,
/// its existence check driven to its end; the reply.
fn make_as(app: &mut Signex, client: &str, args: Value) -> Value {
    let token = app.agent.token().expect("a token").as_str().to_string();
    let text = json!({"token": token, "id": "new_pcb_document", "args": args, "client": client});
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4242),
        input: Input::Line(text.to_string()),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    settle_pending(app, Pending { task, answer })
}

/// [`make_as`] as the client `board-maker`, naming the project by its sheet
/// `a.snxsch` in `dir`, behind the person's tab.
fn make(app: &mut Signex, dir: &Path) -> Value {
    make_as(app, "board-maker", behind_in(dir))
}

fn behind_in(dir: &Path) -> Value {
    json!({"document": dir.join("a.snxsch").display().to_string(), "behind": true})
}

/// The board New PCB makes in the fixture's project `P`.
fn board(dir: &Path) -> PathBuf {
    dir.join("P.snxpcb")
}

fn camera(app: &Signex) -> (f32, f32, f32) {
    app.interaction_state.active_canvas().live_camera()
}

fn reason(reply: &Value) -> &str {
    reply["reason"].as_str().unwrap_or_default()
}

/// `behind=true` is allowed: the board is made with its tab, and the
/// person's active tab, focus, typing and view stay as they were.
#[test]
fn behind_true_makes_the_board_and_leaves_the_persons_tab_focus_and_view() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let before = person_without_tab_strip(&app);
    let (active, view) = (app.document_state.active_tab, camera(&app));

    let reply = make(&mut app, dir.path());

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(has_tab(&app, &board(dir.path())), "the board has its tab");
    assert_eq!(app.document_state.active_tab, active, "the person's tab");
    assert_eq!(camera(&app), view, "the person's view");
    assert_eq!(person_without_tab_strip(&app), before);
}

/// Without `behind`, and with `behind=false`, the channel refuses as it did
/// before: the same reason, no code, nothing made.
#[test]
fn without_behind_the_channel_refuses_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let document = dir.path().join("a.snxsch").display().to_string();
    for args in [
        json!({"document": document}),
        json!({"document": document, "behind": false}),
    ] {
        let reply = make_as(&mut app, "board-maker", args);
        assert_eq!(reply["status"], "refused", "{reply}");
        assert_eq!(reason(&reply), OFF_THE_CHANNEL, "{reply}");
        assert!(reply.get("code").is_none(), "{reply}");
    }
    assert!(!has_tab(&app, &board(dir.path())), "nothing was made");
}

/// The project must be named, as for every document command; a project that
/// opened read-only, or one that is not open, is refused.
#[test]
fn the_project_must_be_named_open_and_not_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let unnamed = make_as(&mut app, "board-maker", json!({"behind": true}));
    assert_eq!(unnamed["status"], "refused", "{unnamed}");
    assert!(
        reason(&unnamed).contains("needs an explicit `document`"),
        "{unnamed}"
    );

    let elsewhere = tempfile::tempdir().unwrap();
    let unopened = make_as(&mut app, "board-maker", behind_in(elsewhere.path()));
    assert_eq!(unopened["status"], "refused", "{unopened}");
    assert!(!has_tab(&app, &board(elsewhere.path())));

    let project = &mut app.document_state.projects[0].data;
    project.unknown.newer_minor_source = Some("snxprj/1.99".into());
    let read_only = make(&mut app, dir.path());
    assert_eq!(read_only["status"], "refused", "{read_only}");
    assert!(reason(&read_only).contains("read-only"), "{read_only}");
    assert!(!has_tab(&app, &board(dir.path())), "nothing was made");
    assert_eq!(app.document_state.projects[0].data.pcb_file, None);
}

/// The project closed and opened again while the board's existence check
/// ran: the document gate passes (its sheet is in an open project again),
/// but the project the request named is gone. The refusal says so; before,
/// it said Messages gives a reason Messages never got.
#[test]
fn a_project_closed_while_the_check_runs_refuses_with_that_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let pending = call_pending(&mut app, "new_pcb_document", behind_in(dir.path()));
    // Close the project and open it again: the same file, a new project.
    let mut reopened = app.document_state.projects.remove(0);
    reopened.id = app.document_state.mint_project_id();
    app.document_state.projects.push(reopened);

    let reply = settle_pending(&mut app, pending);

    assert_eq!(reply["status"], "refused", "{reply}");
    let closed = "the project was closed before the board was made";
    assert!(reason(&reply).contains(closed), "{reply}");
    assert!(!reason(&reply).contains("Messages says why"), "{reply}");
    assert!(!has_tab(&app, &board(dir.path())), "nothing was made");
    assert_eq!(app.document_state.projects[0].data.pcb_file, None);
}

/// The answer carries the board's path and revision, `unsaved: true` and
/// `undoable: false`; the board and the project are not on disk.
#[test]
fn the_answer_names_the_unsaved_board_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let reply = make(&mut app, dir.path());
    assert_eq!(reply["status"], "answered", "{reply}");
    let data = &reply["data"];
    let path = board(dir.path());
    assert_eq!(data["path"], path.display().to_string(), "{reply}");
    assert_eq!(data["kind"], "pcb", "{reply}");
    let revision = app.held_document_revision(&DocumentKey::Pcb(path.clone()));
    assert!(revision.is_some(), "the board has a revision");
    assert_eq!(data["revision"], json!(revision), "{reply}");
    assert_eq!(data["unsaved"], true, "{reply}");
    assert_eq!(data["undoable"], false, "{reply}");
    assert!(!path.exists(), "the board is not written");
    assert!(!dir.path().join("P.snxprj").exists(), "nor the project");
}

/// A name taken by a file on disk, and one taken by a board open unsaved,
/// are refused with their own code; the file and the open board stay.
#[test]
fn a_name_taken_on_disk_or_by_an_open_unsaved_board_is_refused_with_its_code() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let path = board(dir.path());
    std::fs::write(&path, "someone else's file").expect("write the file");
    let on_disk = make(&mut app, dir.path());
    assert_eq!(on_disk["status"], "refused", "{on_disk}");
    assert_eq!(on_disk["code"], "board_name_taken", "{on_disk}");
    assert!(!has_tab(&app, &path), "nothing was made");
    let kept = std::fs::read_to_string(&path).expect("the file is there");
    assert_eq!(kept, "someone else's file");

    std::fs::remove_file(&path).expect("remove the file");
    let made = make(&mut app, dir.path());
    assert_eq!(made["status"], "answered", "{made}");
    let revision = app.held_document_revision(&DocumentKey::Pcb(path.clone()));
    let again = make(&mut app, dir.path());
    assert_eq!(again["status"], "refused", "{again}");
    assert_eq!(again["code"], "board_name_taken", "{again}");
    let tabs = app.document_state.tabs.iter();
    let open = tabs.filter(|tab| tab.path == path).count();
    assert_eq!(open, 1, "the open board is not replaced");
    let still = app.held_document_revision(&DocumentKey::Pcb(path.clone()));
    assert_eq!(still, revision, "the open board is not reused");
}

/// The new tab is marked unsaved, and Messages has one line naming the
/// client that made the board.
#[test]
fn the_tab_is_unsaved_and_messages_names_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    // The diagnostics ring is shared by every test thread (#2227): the
    // client's name is this test's own.
    let client = "board-maker-4168-messages";
    let mark = crate::diagnostics::newest_entry_id();
    let reply = make_as(&mut app, client, behind_in(dir.path()));
    assert_eq!(reply["status"], "answered", "{reply}");
    let path = board(dir.path());
    assert!(has_tab(&app, &path));
    let unsaved = app.document_state.is_document_dirty(&path);
    assert!(unsaved, "the tab is marked unsaved");
    let lines: Vec<String> = crate::diagnostics::entries_since(mark)
        .entries
        .iter()
        .filter(|entry| entry.message.contains(client))
        .map(|entry| entry.message.clone())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("P.snxpcb"), "{lines:?}");
}

/// Closing the tab without saving discards the board, as for any unsaved
/// board: no board file, and the project file on disk does not name it.
#[test]
fn closing_the_tab_without_saving_leaves_no_file_and_no_project_entry() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_in(dir.path());
    let project = dir.path().join("P.snxprj");
    std::fs::write(&project, "the project as last saved").expect("write the project");
    let reply = make(&mut app, dir.path());
    assert_eq!(reply["status"], "answered", "{reply}");
    let path = board(dir.path());
    let idx = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");

    let _ = app.close_tab_now(idx);

    assert!(!has_tab(&app, &path), "the tab is closed");
    assert!(!app.document_state.holds_pcb(&path), "the board is gone");
    assert!(!path.exists(), "no board file");
    let saved = std::fs::read_to_string(&project).expect("the project file");
    assert_eq!(saved, "the project as last saved", "no entry on disk");
}
