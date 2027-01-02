//! #3814: `generate_design_notebook` with `save=true` writes the report on
//! a worker. Written while the agent session ended, its reply is the real
//! result with a note why, never a refusal for a file on disk; a run that
//! wrote nothing is still turned away by a closed gate.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_notebook::generate::generated_path;

use super::{
    AgentCall, AgentMsg, AgentReply, Input, Pending, app_in, call_pending, settle_pending,
};
use crate::app::command::project_name_tests::project_app;
use crate::app::{Message, Signex};
use crate::keymap::permission::AgentPermissionMode as Mode;

/// The project on disk in `dir`, served on the agent channel in Full auto;
/// its sheet, the document a request names.
fn served(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    let project = app.document_state.projects[0].path.clone();
    app.ui_state.agent_connections_enabled = true;
    app.agent.endpoint = Some("test-endpoint".into());
    app.agent.lists_projects = true;
    app.agent
        .permission
        .project_modes
        .insert(project, Mode::FullAuto);
    (app, dir.path().join("top.snxsch"))
}

fn generate(app: &mut Signex, sheet: &Path, save: bool, end: fn(&mut Signex)) -> Value {
    let args = json!({"document": sheet.display().to_string(), "save": save});
    let pending = call_pending(app, "generate_design_notebook", args);
    end(app);
    settle_pending(app, pending)
}

fn reason(reply: &Value) -> &str {
    reply["reason"].as_str().unwrap_or_default()
}

#[test]
fn a_report_written_when_connections_went_off_reports_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, sheet) = served(&dir);

    let reply = generate(&mut app, &sheet, true, |app| {
        app.ui_state.agent_connections_enabled = false;
    });

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(reason(&reply).contains("session ended"), "{reply}");
    assert!(
        reason(&reply).contains("agent connections are off"),
        "{reply}"
    );
    assert_eq!(reply["data"]["written"], true, "{reply}");
    assert!(dir.path().join(generated_path()).is_file());
}

#[test]
fn a_report_written_when_the_session_token_changed_reports_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, sheet) = served(&dir);

    let reply = generate(&mut app, &sheet, true, |app| app.agent.rotate_ids());

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(
        reason(&reply).contains("the session token is missing or wrong"),
        "{reply}"
    );
    assert!(dir.path().join(generated_path()).is_file());
}

/// #2410: a reuse block whose file is written is answered with the block,
/// also when the board moved off the request's `if_revision` during the
/// write. "Nothing ran" would be wrong of the file on disk.
#[test]
fn a_written_block_is_reported_when_the_board_moved_during_the_write() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let board = dir.path().join("board.snxpcb");
    let pcb = crate::app::board_reuse::tests::board();
    let moved = pcb.footprints[0].uuid;
    app.open_pcb_tab(board.clone(), "board".into(), pcb);
    crate::test_adapter::saves_to_disk(&mut app);
    let save =
        |name: &str| json!({"document": board.display().to_string(), "name": name, "ids": "U1"});
    // The project's blocks are read before this one is saved, so the next
    // save waits for its write alone.
    let first = call_pending(&mut app, "save_board_reuse_block", save("first"));
    let first = settle_pending(&mut app, first);
    assert_eq!(first["status"], "answered", "{first}");

    let started = app.document_state.pcb_revisions[&board];
    let token = app.agent.token().expect("a token").as_str().to_string();
    let line = json!({
        "token": token, "id": "save_board_reuse_block", "args": save("amp"),
        "if_revision": started,
    });
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(4242),
        input: Input::Line(line.to_string()),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    let step = BoardCommand::MoveFootprint {
        footprint: moved,
        to: signex_types::pcb::Point::new(1.0, 2.0),
    };
    app.execute_board_commands(&board, vec![step], None)
        .expect("the person moves a part");
    assert_ne!(app.document_state.pcb_revisions[&board], started);

    let reply = settle_pending(&mut app, Pending { task, answer });

    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["name"], "amp", "{reply}");
    assert!(dir.path().join("reuse-blocks/amp.snxpcb").is_file());
}

/// A run without `save` writes nothing, so it only answers: a closed gate
/// turns it away as before (#3697).
#[test]
fn a_report_that_was_not_written_is_turned_away_by_a_closed_gate() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, sheet) = served(&dir);

    let reply = generate(&mut app, &sheet, false, |app| {
        app.ui_state.agent_connections_enabled = false;
    });

    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(
        reason(&reply).contains("agent connections are off"),
        "{reply}"
    );
    assert!(!reason(&reply).contains("session ended"), "{reply}");
    assert!(!dir.path().join(generated_path()).exists());
}
