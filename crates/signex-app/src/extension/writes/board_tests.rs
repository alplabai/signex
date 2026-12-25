//! #4045: engine commands an extension submits to an open board apply as
//! one undo step through the app's checked board path, or are refused with
//! the board unchanged and no undo step.

use std::path::PathBuf;

use signex_engine::pcb::{BoardCommand, BoardCommandError};
use signex_types::document_id::DocumentId;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_sketch::BakedBoard;
use signex_types::sketch::SketchData;

use super::test_writer::{Book, Fire, fire, hold};
use super::test_writer::{FireLater, queue, send_as, writer_app};
use super::{BoardCommandsRequest, WriteRefused, submit_board_commands};
use crate::app::{BoardEditError, Message, Signex};
use crate::dock::DockMessage;
use crate::extension::{PermissionClass, Requester};

const BOARD_UUID: u128 = 0x4045;

fn path() -> PathBuf {
    PathBuf::from("/w/extension-writes/board.snxpcb")
}

fn id() -> DocumentId {
    DocumentId::from_uuid(uuid::Uuid::from_u128(BOARD_UUID)).expect("a board id")
}

fn empty_board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::from_u128(BOARD_UUID)}))
        .expect("a board")
}

/// The writer installed and `board` open at [`path`].
fn app_on(board: PcbBoard) -> (Signex, std::sync::Arc<std::sync::Mutex<Book>>) {
    let (mut app, book) = writer_app();
    app.open_pcb_tab(path(), "board".into(), board);
    (app, book)
}

fn outline(x: f64) -> BoardCommand {
    BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x, y: 0.0 },
            Point { x, y: 10.0 },
        ],
    }
}

fn revision(app: &Signex) -> u64 {
    app.document_state
        .board_engine(&path())
        .expect("the board is open")
        .revision()
}

fn undo_len(app: &Signex) -> usize {
    app.document_state
        .board_engine(&path())
        .expect("the board is open")
        .undo_len()
}

fn board_text(app: &Signex) -> String {
    let board = app.document_state.pcb_board(&path()).expect("the board");
    serde_json::to_string(board).expect("the board serialises")
}

fn ask(commands: Vec<BoardCommand>, expected_revision: u64) -> crate::app::Message {
    let request = BoardCommandsRequest {
        document: id(),
        commands,
        label: "Extension outline".into(),
        expected_revision,
    };
    submit_board_commands(&super::test_writer::writer_id(), request)
}

/// The one reply the writer got.
fn the_result(book: &std::sync::Arc<std::sync::Mutex<Book>>) -> Result<u64, WriteRefused> {
    let book = book.lock().expect("the book");
    assert_eq!(book.applied.len(), 1, "one reply: {:?}", book.applied);
    book.applied[0].result.clone()
}

#[test]
fn an_outline_from_an_extension_is_one_undo_step_and_undo_restores_the_old_one() {
    let (mut app, book) = app_on(empty_board());
    let before = board_text(&app);
    let old = revision(&app);
    queue(&book, ask(vec![outline(10.0)], old));

    fire(&mut app);

    let new = the_result(&book).expect("the outline applies");
    assert_eq!(new, revision(&app), "the reply is the new revision");
    assert_ne!(new, old);
    let board = app.document_state.pcb_board(&path()).expect("the board");
    let BoardCommand::SetBoardOutline { outline: wanted } = outline(10.0) else {
        unreachable!()
    };
    assert_eq!(board.outline, wanted);
    assert_eq!(undo_len(&app), 1, "one undo step");
    assert!(app.step_board_history(&path(), true), "undo runs");
    assert_eq!(board_text(&app), before, "undo restores the old outline");
}

/// Send `commands` built at `expected` and check the board did not move.
fn refused(
    app: &mut Signex,
    book: &std::sync::Arc<std::sync::Mutex<Book>>,
    commands: Vec<BoardCommand>,
    expected: u64,
) -> WriteRefused {
    let before = board_text(app);
    let steps = undo_len(app);
    queue(book, ask(commands, expected));
    fire(app);
    let refusal = the_result(book).expect_err("the step is refused");
    assert_eq!(board_text(app), before, "the board is unchanged");
    assert_eq!(undo_len(app), steps, "no undo step");
    refusal
}

#[test]
fn a_stale_revision_is_refused_with_the_board_unchanged() {
    let (mut app, book) = app_on(empty_board());
    let stale = revision(&app) + 7;
    let refusal = refused(&mut app, &book, vec![outline(10.0)], stale);
    assert!(
        matches!(
            refusal,
            WriteRefused::Board(BoardEditError::Refused(
                BoardCommandError::StaleRevision { .. }
            ))
        ),
        "{refusal:?}"
    );
}

#[test]
fn a_read_only_board_is_refused_with_the_board_unchanged() {
    let mut board = empty_board();
    board.unknown.newer_minor_source = Some("snxpcb/1.99".into());
    let (mut app, book) = app_on(board);
    let at = revision(&app);
    let refusal = refused(&mut app, &book, vec![outline(10.0)], at);
    assert_eq!(
        refusal,
        WriteRefused::Board(BoardEditError::ReadOnly(path()))
    );
}

#[test]
fn a_leased_board_is_refused_with_the_board_unchanged() {
    let (mut app, book) = app_on(empty_board());
    hold(&book, &path());
    let at = revision(&app);
    let refusal = refused(&mut app, &book, vec![outline(10.0)], at);
    assert!(
        matches!(&refusal, WriteRefused::Board(BoardEditError::Leased(_))),
        "{refusal:?}"
    );
}

#[test]
fn an_outline_the_board_sketch_owns_is_refused_unchanged() {
    let (mut app, book) = app_on(empty_board());
    let baked = BakedBoard {
        outline: Some(vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 5.0, y: 0.0 },
            Point { x: 5.0, y: 5.0 },
        ]),
        ..BakedBoard::default()
    };
    let sketch = BoardCommand::set_board_sketch(SketchData::default(), baked);
    app.execute_board_commands(&path(), vec![sketch], None)
        .expect("fixture: the sketch owns the outline");
    let at = revision(&app);
    let refusal = refused(&mut app, &book, vec![outline(10.0)], at);
    assert_eq!(
        refusal,
        WriteRefused::Board(BoardEditError::Refused(
            BoardCommandError::OutlineOwnedBySketch
        ))
    );
}

#[test]
fn a_command_that_replaces_the_whole_board_is_refused_unchanged() {
    let (mut app, book) = app_on(empty_board());
    let at = revision(&app);
    let whole = BoardCommand::ReplaceBoard {
        board: Box::new(empty_board()),
    };
    let refusal = refused(&mut app, &book, vec![outline(10.0), whole], at);
    let WriteRefused::Refused(reason) = refusal else {
        panic!("refused by the host: {refusal:?}");
    };
    assert!(reason.contains(&path().display().to_string()), "{reason}");
}

#[test]
fn a_list_whose_last_command_fails_applies_none_of_it() {
    let (mut app, book) = app_on(empty_board());
    let at = revision(&app);
    let missing = BoardCommand::MoveFootprint {
        footprint: uuid::Uuid::from_u128(0x99),
        to: Point { x: 1.0, y: 1.0 },
    };
    let refusal = refused(&mut app, &book, vec![outline(10.0), missing], at);
    assert!(
        matches!(
            refusal,
            WriteRefused::Board(BoardEditError::Refused(
                BoardCommandError::FootprintNotFound(_)
            ))
        ),
        "{refusal:?}"
    );
}

/// A request a command client started with read permission only: refused
/// when the extension sends it at once and when it sends it from a
/// deferred task.
#[test]
fn a_request_without_edit_permission_is_refused_directly_and_from_a_deferred_task() {
    let reader = Requester::CommandClient {
        admitted: PermissionClass::Read,
    };
    let sends: [fn(&mut Signex, Requester); 2] = [
        |app, requester| send_as(app, requester, Fire),
        |app, requester| send_as(app, requester, FireLater),
    ];
    for send in sends {
        let (mut app, book) = app_on(empty_board());
        let before = board_text(&app);
        queue(&book, ask(vec![outline(10.0)], revision(&app)));

        send(&mut app, reader);

        assert_eq!(
            the_result(&book),
            Err(WriteRefused::NotPermitted {
                needed: PermissionClass::Edit,
                admitted: PermissionClass::Read,
            })
        );
        assert_eq!(board_text(&app), before, "the board is unchanged");
        assert_eq!(undo_len(&app), 0, "no undo step");
        let book = book.lock().expect("the book");
        assert_eq!(book.requesters, [reader], "the reply keeps the requester");
    }
}

/// Review of #4045: an ask the extension wraps in a dock message reaches
/// the same write, so it keeps the client's permissions too, also when it
/// is sent from a deferred task, outside the client's run.
#[test]
fn an_ask_wrapped_in_a_dock_message_keeps_the_clients_permissions() {
    let reader = Requester::CommandClient {
        admitted: PermissionClass::Read,
    };
    let (mut app, book) = app_on(empty_board());
    let before = board_text(&app);
    let Message::Extension(inner) = ask(vec![outline(10.0)], revision(&app)) else {
        panic!("an ask is an extension message");
    };
    queue(&book, Message::Dock(DockMessage::Extension(inner)));

    send_as(&mut app, reader, FireLater);

    assert_eq!(
        the_result(&book),
        Err(WriteRefused::NotPermitted {
            needed: PermissionClass::Edit,
            admitted: PermissionClass::Read,
        })
    );
    assert_eq!(board_text(&app), before, "the board is unchanged");
    assert_eq!(undo_len(&app), 0, "no undo step");
}

/// Review of #4045: a row menu pick runs the message it carries, so an ask
/// the extension wraps in one keeps the client's permissions too, also when
/// it is sent from a deferred task, outside the client's run.
#[test]
fn an_ask_wrapped_in_a_row_menu_pick_keeps_the_clients_permissions() {
    use crate::app::ErcMsg;
    use crate::app::schematic_layout::LayoutRulesMsg;
    let reader = Requester::CommandClient {
        admitted: PermissionClass::Read,
    };
    let (mut app, book) = app_on(empty_board());
    let before = board_text(&app);
    let inner = ask(vec![outline(10.0)], revision(&app));
    let picked = LayoutRulesMsg::RowMenuPicked(Box::new(inner));
    queue(&book, Message::Erc(ErcMsg::Layout(picked)));

    send_as(&mut app, reader, FireLater);

    assert_eq!(
        the_result(&book),
        Err(WriteRefused::NotPermitted {
            needed: PermissionClass::Edit,
            admitted: PermissionClass::Read,
        })
    );
    assert_eq!(board_text(&app), before, "the board is unchanged");
    assert_eq!(undo_len(&app), 0, "no undo step");
}

/// An empty command list applies nothing: no undo step, the revision as it
/// was (docs/DECISIONS.md, #4045).
#[test]
fn an_empty_command_list_applies_nothing_and_answers_the_unchanged_revision() {
    let (mut app, book) = app_on(empty_board());
    let before = board_text(&app);
    let at = revision(&app);
    queue(&book, ask(Vec::new(), at));

    fire(&mut app);

    assert_eq!(the_result(&book), Ok(at));
    assert_eq!(board_text(&app), before, "the board is unchanged");
    assert_eq!(undo_len(&app), 0, "no undo step");
}

/// Engine commands go to boards only: a document that is not a board is
/// refused, naming it.
#[test]
fn a_document_that_is_not_a_board_is_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, book) = app_on(empty_board());
    let path = dir.path().join("part.snxsym");
    let content = super::library_tests::symbol("Part");
    let super::LibraryContent::Symbol(file) = &content else {
        unreachable!()
    };
    let symbol = DocumentId::from_uuid(file.file_uuid).expect("an id");
    super::library_tests::open(&mut app, &book, &path, content.clone()).expect("it opens");
    let request = BoardCommandsRequest {
        document: symbol,
        commands: vec![outline(10.0)],
        label: "Extension outline".into(),
        expected_revision: 0,
    };
    queue(
        &book,
        submit_board_commands(&super::test_writer::writer_id(), request),
    );

    fire(&mut app);

    let refusal = the_result(&book).expect_err("not a board");
    let WriteRefused::Refused(reason) = refusal else {
        panic!("refused by the host: {refusal:?}");
    };
    assert!(reason.contains("not a board"), "{reason}");
    assert!(reason.contains(&symbol.to_string()), "{reason}");
}

#[test]
fn a_deferred_request_of_the_person_applies() {
    let (mut app, book) = app_on(empty_board());
    queue(&book, ask(vec![outline(10.0)], revision(&app)));
    send_as(&mut app, Requester::Person, FireLater);
    assert!(the_result(&book).is_ok());
    assert_eq!(undo_len(&app), 1);
}
