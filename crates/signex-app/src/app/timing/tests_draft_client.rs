//! #4218: a single command from a command client lands the person's typed
//! timing Source first, as the person's own undo step, and never reports
//! that step as its own undo group: a client that reverts its group takes
//! back only what it did. An edit list does the same (#3615).

use std::path::Path;

use signex_types::schematic::{FillType, Point, SchDrawing, SchematicSheet};
use uuid::Uuid;

use super::tests_draft::{STORED, TYPED, diagram_count, diagram_id, send, stored_on, type_source};
use super::tests_draft_agent::{project_with, project_with_diagram, select};
use crate::app::agent::Origin;
use crate::app::command::{
    AgentGatePassed, CommandArgs, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::{EditMsg, Message, Signex, UiMsg};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::{DrawingFieldId, PanelMsg};
use crate::task_driver::TaskDriver;

/// `id` with `operands`, sent as a command client sends one command.
fn as_client(app: &mut Signex, id: &str, operands: &[String]) -> RequestOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    let request = CommandRequest::new(command, args);
    let (outcome, task) = app.with_origin(Origin::agent(Some(42)), |app| {
        let subject = app.agent_subject();
        app.run_command_request(surface, subject, request)
    });
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
    send(app, Message::Ui(UiMsg::Noop));
    outcome
}

fn document(sheet: &Path) -> String {
    format!("document={}", sheet.display())
}

fn undo(app: &mut Signex) {
    send(app, Message::Edit(EditMsg::Undo));
}

fn delete_the_diagram(app: &mut Signex, sheet: &Path) -> RequestOutcome {
    let ids = format!("ids={}", diagram_id());
    as_client(app, "delete_selection", &[document(sheet), ids])
}

#[test]
fn a_client_save_reports_no_group_for_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let outcome = as_client(&mut app, "save_document", &[document(&path)]);
    assert!(
        !matches!(outcome, RequestOutcome::Refused { .. }),
        "{outcome:?}"
    );
    assert_eq!(outcome.undo_group(), None, "{outcome:?}");
    assert_eq!(stored_on(&app, &path), TYPED, "the draft landed");
    undo(&mut app);
    assert_eq!(stored_on(&app, &path), STORED, "as the person's own step");
}

#[test]
fn a_client_delete_reports_a_group_holding_only_the_delete() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let outcome = delete_the_diagram(&mut app, &path);
    assert!(outcome.undo_group().is_some(), "{outcome:?}");
    assert_eq!(diagram_count(&app, &path), 0, "the diagram is deleted");
    undo(&mut app);
    assert_eq!(diagram_count(&app, &path), 1, "one undo: the delete only");
    assert_eq!(stored_on(&app, &path), TYPED);
    undo(&mut app);
    assert_eq!(stored_on(&app, &path), STORED, "the draft was its own step");
}

#[test]
fn a_client_reverting_its_group_keeps_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let group = delete_the_diagram(&mut app, &path)
        .undo_group()
        .expect("the delete's group");
    let reverted = as_client(
        &mut app,
        "revert",
        &[document(&path), format!("group={}", group.get())],
    );
    assert!(
        !matches!(reverted, RequestOutcome::Refused { .. }),
        "{reverted:?}"
    );
    assert_eq!(diagram_count(&app, &path), 1, "the client's delete is gone");
    assert_eq!(stored_on(&app, &path), TYPED, "the typed text is kept");
}

const SAVED_WIDTH: f64 = 20.0;

fn rect_width(app: &Signex, sheet: &Path) -> f64 {
    match &app.document_state.engines[sheet].document().drawings[0] {
        SchDrawing::Rect { start, end, .. } => (end.x - start.x).abs(),
        other => panic!("not a rectangle: {other:?}"),
    }
}

/// The person's drawing value still being typed when a client's save
/// arrives is settled as the person's own step, never in the client's
/// group (as it was before #4218; pinned here).
#[test]
fn a_typed_drawing_value_stays_out_of_a_client_group() {
    let dir = tempfile::tempdir().expect("tempdir");
    let rect = SchDrawing::Rect {
        uuid: Uuid::now_v7(),
        start: Point::new(10.0, 10.0),
        end: Point::new(10.0 + SAVED_WIDTH, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    let rect_id = rect.uuid();
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        drawings: vec![rect],
        ..Default::default()
    };
    let (mut app, paths) = project_with(dir.path(), vec![("main.snxsch", sheet)]);
    let path = paths[0].clone();
    select(&mut app, rect_id);
    let typing = PanelMsg::DrawingFieldTyping(DrawingFieldId::RectWidth, "45".into());
    let _ = app.update(Message::Dock(DockMessage::Panel(typing)));
    assert_eq!(rect_width(&app, &path), 45.0, "the preview is shown");
    let outcome = as_client(&mut app, "save_document", &[document(&path)]);
    assert_eq!(outcome.undo_group(), None, "{outcome:?}");
    assert_eq!(rect_width(&app, &path), 45.0, "the typed value is kept");
    undo(&mut app);
    assert_eq!(rect_width(&app, &path), SAVED_WIDTH, "its own step");
}
