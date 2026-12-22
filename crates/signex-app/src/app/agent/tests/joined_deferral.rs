//! #4166: a joined command that waited for its reads and then waits again
//! folds into its group when what it waits for is its DRC check (its edit
//! landed), and otherwise takes back what it recorded until it runs, so
//! nothing changed. The command is a stub: its run lands one board step,
//! then owes a check or another read.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_engine::UndoGroupId;
use signex_engine::pcb::BoardCommand;
use signex_types::pcb::Point;

use super::call_settled;
use super::owed_copper::{app_with, route, route_board};
use crate::app::Signex;
use crate::app::agent::deferred::WaitingReply;
use crate::app::agent::{AgentReply, CheckedEdit, WaitingCommand};
use crate::app::command::{CheckedAnswer, CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

/// The board at `path`, to compare.
fn board_of(app: &Signex, path: &Path) -> String {
    format!("{:?}", app.document_state.pcb_board(path))
}

/// A board with a waited route of the client's: its path, the route's
/// group and the board before the route.
pub(super) fn routed() -> (tempfile::TempDir, Signex, PathBuf, UndoGroupId, String) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), route_board());
    let before = board_of(&app, &path);
    let reply = call_settled(&mut app, "place_board_quick_route", route(&path));
    let group = reply["data"]["group"].as_u64().expect("the route's group");
    (dir, app, path, UndoGroupId::new(group), before)
}

/// `set_board_outline` joining `group`, waiting for its reads as the
/// socket request of the client that made `group` would.
pub(super) fn waiting_join(
    app: &mut Signex,
    path: &Path,
    group: UndoGroupId,
) -> (
    WaitingCommand,
    iced::futures::channel::oneshot::Receiver<String>,
) {
    let command = AppCommandId::new("set_board_outline").expect("a catalog id");
    let operands = [
        format!("document={}", path.display()),
        format!("join_group={}", group.get()),
        "start=-5,-5".to_string(),
        "end=15,5".to_string(),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let origin = app.document_state.agent_edits.origins[&group].clone();
    let waiting = app.with_origin(origin.clone(), |app| app.wait_for_command(&command, &args));
    let (reply, answer) = AgentReply::channel();
    let peer = app.with_origin(origin, |app| app.agent_peer());
    let socket = WaitingReply {
        id: Some("joined".to_string()),
        pid: Some(4242),
        peer,
        subject: app.agent_subject(),
        reply,
        token: app.agent.token().map(|t| t.as_str().to_string()),
        if_revision: None,
        closed: false,
    };
    app.agent.waiting.insert(waiting.ticket, socket);
    (waiting, answer)
}

fn new_outline() -> BoardCommand {
    BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: -5.0, y: -5.0 },
            Point { x: 15.0, y: -5.0 },
            Point { x: 15.0, y: 5.0 },
        ],
    }
}

/// The stub's reads landed: it lands one board step, then waits for the
/// DRC check of its copper. Its step folds into the group, the check names
/// the group, and the request waits on the check's ticket. Fails on the
/// code before: the step stays a plain step of its own over the group.
#[test]
fn a_joined_run_that_waits_for_reads_then_its_check_folds_into_the_group() {
    let (_dir, mut app, path, group, before) = routed();
    let (waiting, _answer) = waiting_join(&mut app, &path, group);
    let ticket = waiting.ticket;
    let (command, args) = (waiting.command.clone(), waiting.args.clone());
    let board = path.clone();

    let _task = app.finish_waiting_command(waiting, &path, move |app| {
        app.execute_board_commands(&board, vec![new_outline()], None)
            .expect("the stub's step");
        let edit = CheckedEdit {
            command: &command,
            args: &args,
            board: &board,
            answer: json!({}),
            shape: CheckedAnswer::Route,
        };
        CommandOutcome::Deferred {
            ticket: app.owe_copper_check(edit),
        }
    });

    let engine = app.document_state.board_engine(&path).expect("the board");
    assert_eq!(engine.undo_len(), 1, "the stub's step folded");
    assert_eq!(engine.next_undo_group(), Some(group));
    let next = *(app.agent.owed_copper.keys().next()).expect("the check is owed");
    assert_eq!(
        app.copper_check_group(next),
        Some(group),
        "it names the group"
    );
    assert!(
        app.agent.waiting.contains_key(&next),
        "the request waits on it"
    );
    assert!(!app.agent.waiting.contains_key(&ticket));

    let document = path.display().to_string();
    let reverted = call_settled(
        &mut app,
        "revert",
        json!({"document": document, "group": group.get()}),
    );
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert_eq!(
        board_of(&app, &path),
        before,
        "the route and the stub's step went back"
    );
}

/// #4166: the reads of a joined request land after its request was
/// answered (refused while it waited), so nobody waits on it: its join is
/// refused again (`join_needs_client`) and that code is not left behind
/// for the next reply, which would otherwise carry it. The run never runs.
#[test]
fn a_joined_read_landing_after_its_refusal_leaves_no_refusal_code() {
    let (_dir, mut app, path, group, _) = routed();
    let held = |app: &Signex| format!("{:?}", app.document_state.pcb_board(&path));
    let before = held(&app);
    let (waiting, _answer) = waiting_join(&mut app, &path, group);
    app.agent.waiting.remove(&waiting.ticket);
    app.document_state.clear_refusal_code();

    let _task = app.finish_waiting_command(waiting, &path, |_| {
        panic!("a join nobody waits on does not run")
    });

    assert_eq!(app.document_state.refusal_code(), None, "no code is left");
    assert_eq!(held(&app), before, "nothing changed");
}

/// The stub lands one board step, then waits for another read: what it
/// recorded goes back, so the board, its history and the group are as
/// before; it joins when it runs. Fails on the code before: its plain step
/// stays on top of the group.
#[test]
fn a_joined_run_that_waits_for_another_read_changes_nothing() {
    let (_dir, mut app, path, group, _) = routed();
    let held = |app: &Signex| {
        let engine = app.document_state.board_engine(&path).expect("the board");
        let dirty = app.document_state.is_document_dirty(&path);
        let top = (
            engine.undo_len(),
            engine.next_undo_group(),
            engine.can_redo(),
        );
        format!("{:?}|{dirty}|{top:?}", engine.board())
    };
    let before = held(&app);
    let (waiting, _answer) = waiting_join(&mut app, &path, group);
    let (command, args) = (waiting.command.clone(), waiting.args.clone());
    let board = path.clone();

    let _task = app.finish_waiting_command(waiting, &path, move |app| {
        app.execute_board_commands(&board, vec![new_outline()], None)
            .expect("the stub's step");
        let again = app.wait_for_command(&command, &args);
        CommandOutcome::Deferred {
            ticket: again.ticket,
        }
    });

    assert_eq!(held(&app), before, "nothing changed");
}
