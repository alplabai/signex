//! #4043, #4045 (maintainer comment): a `Message::Extension` carries who
//! started the request, so a request an extension passes to itself keeps
//! the original requester and its permissions. The writer's command reaches
//! the write through two of its own messages.

use signex_engine::pcb::BoardCommand;
use signex_types::document_id::DocumentId;
use signex_types::pcb::{PcbBoard, Point};

use super::test_writer::{FORWARD_EDIT, FORWARD_READ, queue, writer_app, writer_id};
use super::{BoardCommandsRequest, WriteRefused, submit_board_commands};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::origin::Origin;
use crate::extension::{PermissionClass, Requester};
use crate::keymap::AppCommandId;
use crate::task_driver::TaskDriver;

const BOARD_UUID: u128 = 0x4046;

fn path() -> std::path::PathBuf {
    std::path::PathBuf::from("/w/extension-writes/forwarded.snxpcb")
}

/// Who runs the writer's command.
#[derive(Clone, Copy)]
enum RunBy {
    Person,
    Client,
}

/// Run `command` as `by`, with an outline ask in the writer's book that its
/// second message sends; the one reply and its requester.
fn run_forwarded(command: &str, by: RunBy) -> (Signex, Result<u64, WriteRefused>, Requester) {
    let (mut app, book) = writer_app();
    let board: PcbBoard =
        serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::from_u128(BOARD_UUID)}))
            .expect("a board");
    app.open_pcb_tab(path(), "forwarded".into(), board);
    let revision = app
        .document_state
        .board_engine(&path())
        .expect("open")
        .revision();
    let request = BoardCommandsRequest {
        document: DocumentId::from_uuid(uuid::Uuid::from_u128(BOARD_UUID)).expect("an id"),
        commands: vec![BoardCommand::SetBoardOutline {
            outline: vec![
                Point { x: 0.0, y: 0.0 },
                Point { x: 4.0, y: 0.0 },
                Point { x: 4.0, y: 4.0 },
            ],
        }],
        label: "Forwarded outline".into(),
        expected_revision: revision,
    };
    queue(&book, submit_board_commands(&writer_id(), request));
    let id = AppCommandId::new(command).expect("a command id");
    let run = |app: &mut Signex| app.dispatch_command_reporting(&id, CommandArgs::none(), None);
    let (outcome, task) = match by {
        RunBy::Person => run(&mut app),
        RunBy::Client => app.with_origin(Origin::agent(Some(7)), run),
    };
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the messages settle");
    let book = book.lock().expect("the book");
    assert_eq!(book.applied.len(), 1, "one reply: {:?}", book.applied);
    let reply = (book.applied[0].result.clone(), book.requesters[0]);
    drop(book);
    (app, reply.0, reply.1)
}

fn undo_len(app: &Signex) -> usize {
    app.document_state
        .board_engine(&path())
        .expect("open")
        .undo_len()
}

#[test]
fn a_client_let_in_for_reads_cannot_write_through_two_forwarded_messages() {
    let (app, result, requester) = run_forwarded(FORWARD_READ, RunBy::Client);
    let reader = Requester::CommandClient {
        admitted: PermissionClass::Read,
    };
    assert_eq!(
        result,
        Err(WriteRefused::NotPermitted {
            needed: PermissionClass::Edit,
            admitted: PermissionClass::Read,
        })
    );
    assert_eq!(
        requester, reader,
        "the reply carries the original requester"
    );
    assert_eq!(undo_len(&app), 0, "nothing changed");
}

#[test]
fn a_client_let_in_for_edits_writes_through_two_forwarded_messages() {
    let (app, result, requester) = run_forwarded(FORWARD_EDIT, RunBy::Client);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        requester,
        Requester::CommandClient {
            admitted: PermissionClass::Edit,
        }
    );
    assert_eq!(undo_len(&app), 1);
}

#[test]
fn the_persons_command_writes_through_two_forwarded_messages() {
    let (app, result, requester) = run_forwarded(FORWARD_READ, RunBy::Person);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(requester, Requester::Person);
    assert_eq!(undo_len(&app), 1);
}
