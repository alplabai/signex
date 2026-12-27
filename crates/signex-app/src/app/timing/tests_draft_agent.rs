//! #3577: an agent's `apply_edits` list comes after what the person is
//! typing. Every typed timing Source, on every sheet, lands first as its own
//! undo step outside the agent's group, and stays when the list refuses. A
//! drawing value still being typed is settled the same way. The lists are
//! sent as agent requests, the path that runs the request's own settle. An
//! agent addresses only the documents of an open project
//! (`document_entries`), so every sheet here is a project's.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_commands::agent::{Event, Status};
use signex_types::schematic::{
    FillType, Point, SchDrawing, SchematicSheet, SelectedItem, SelectedKind,
};
use uuid::Uuid;

use super::tests_draft::{
    STORED, TYPED, diagram_count, diagram_id, diagram_on, field_text, send, sheet_with_diagram,
    stored_on, type_source,
};
use super::tests_draft_close::holds_typed;
use super::tests_place::{answered, run_id};
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{
    AgentGatePassed, CommandArgs, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex, UiMsg};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::{DrawingFieldId, PanelMsg};
use crate::task_driver::TaskDriver;

/// An id no object of any sheet here has.
fn unknown_id() -> String {
    Uuid::from_u128(0x3577_0001).to_string()
}

pub(super) fn empty_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        ..Default::default()
    }
}

/// A project in `dir` listing `sheets`, each open in a tab of that project,
/// the last one in view; and their paths.
pub(super) fn project_with(
    dir: &Path,
    sheets: Vec<(&str, SchematicSheet)>,
) -> (Signex, Vec<PathBuf>) {
    let names: Vec<&str> = sheets.iter().map(|(name, _)| *name).collect();
    let mut app = app_workspace(&dir.to_string_lossy(), &names);
    app.ui_state.first_run_tour_open = false;
    let project = app.document_state.projects[0].id;
    let mut paths = Vec::new();
    for (name, sheet) in sheets {
        let path = dir.join(name);
        add_sheet_with(&mut app, &path, sheet);
        let tab = app.document_state.tabs.last_mut().expect("the tab");
        tab.project_id = Some(project);
        paths.push(path);
    }
    (app, paths)
}

/// A project whose one sheet `main.snxsch` holds the diagram, selected.
pub(super) fn project_with_diagram(dir: &Path) -> (Signex, PathBuf) {
    let (mut app, paths) = project_with(dir, vec![("main.snxsch", sheet_with_diagram())]);
    select(&mut app, diagram_id());
    (app, paths[0].clone())
}

fn revision(app: &Signex, sheet: &Path) -> u64 {
    app.document_state.engines[sheet].revision()
}

/// `apply_edits` on `sheet` at its revision now, with `others` as
/// `expect_revisions`, sent as an agent's request; then the message it came
/// in ends, as every message does.
fn agent_list_with(
    app: &mut Signex,
    sheet: &Path,
    others: Option<Value>,
    edits: Value,
) -> RequestOutcome {
    let command = AppCommandId::new("apply_edits").expect("a catalog id");
    let mut operands = vec![
        format!("document={}", sheet.display()),
        format!("expect_revision={}", revision(app, sheet)),
        format!("edits={edits}"),
    ];
    if let Some(others) = others {
        operands.push(format!("expect_revisions={others}"));
    }
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    let (outcome, task) =
        app.run_command_request(agent, subject, CommandRequest::new(command, args));
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
    send(app, Message::Ui(UiMsg::Noop));
    outcome
}

fn agent_list(app: &mut Signex, sheet: &Path, edits: Value) -> RequestOutcome {
    agent_list_with(app, sheet, None, edits)
}

fn is_refused(outcome: &RequestOutcome) -> bool {
    matches!(outcome, RequestOutcome::Refused { .. })
}

/// The edit `set_object_position id=<unknown>` refuses a list as its
/// `index`th edit, and nothing else does.
fn assert_refused_by_the_unknown_id(outcome: &RequestOutcome, index: usize) {
    let RequestOutcome::Refused { reason, .. } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    let edit = format!("edit {index} (`set_object_position`)");
    assert!(reason.contains(&edit), "{reason}");
    assert!(reason.contains(&unknown_id()), "{reason}");
}

fn bad_step() -> Value {
    json!({"id": "set_object_position", "args": {"id": unknown_id(), "at": [0, 0]}})
}

fn undo(app: &mut Signex) {
    send(app, Message::Edit(EditMsg::Undo));
}

pub(super) fn select(app: &mut Signex, id: Uuid) {
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(id, SelectedKind::Drawing)];
    app.update_selection_info();
    app.refresh_panel_ctx();
}

fn junctions(app: &Signex, sheet: &Path) -> usize {
    app.document_state.engines[sheet].document().junctions.len()
}

fn scale_150() -> Value {
    json!({"id": "set_timing_diagram", "args": {"id": diagram_id().to_string(), "scale": 150}})
}

/// (a) A later edit refuses: the list rolls back, and the typed text is
/// still the diagram's source and the field's text.
#[test]
fn a_refused_agent_list_keeps_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let outcome = agent_list(&mut app, &path, json!([scale_150(), bad_step()]));
    assert_refused_by_the_unknown_id(&outcome, 2);
    assert_eq!(stored_on(&app, &path), TYPED, "the draft's own step stays");
    assert_eq!(field_text(&app).as_deref(), Some(TYPED));
}

/// `preview_edits` on `sheet` at its revision now, sent as an agent's request;
/// then the message it came in ends.
fn agent_preview(app: &mut Signex, sheet: &Path, edits: Value) -> RequestOutcome {
    let command = AppCommandId::new("preview_edits").expect("a catalog id");
    let operands = [
        format!("document={}", sheet.display()),
        format!("expect_revision={}", revision(app, sheet)),
        format!("edits={edits}"),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    let (outcome, task) =
        app.run_command_request(agent, subject, CommandRequest::new(command, args));
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
    outcome
}

/// #4148 review: a preview runs on a copy of the sheet, and a timing edit
/// lands the typed drafts it finds. The typed text is still the person's
/// draft after a preview, also after a refused one, and nothing of it or of
/// the preview is on the sheet.
#[test]
fn a_preview_keeps_the_typed_source_a_draft() {
    for (edits, refused) in [
        (json!([scale_150()]), false),
        (json!([scale_150(), bad_step()]), true),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, path) = project_with_diagram(dir.path());
        type_source(&mut app, TYPED);
        let (before, at) = (diagram_on(&app, &path), revision(&app, &path));

        let outcome = agent_preview(&mut app, &path, edits);

        assert_eq!(is_refused(&outcome), refused, "{outcome:?}");
        assert_eq!(field_text(&app).as_deref(), Some(TYPED));
        assert!(holds_typed(&app, &path), "still a draft of its sheet");
        assert_eq!(diagram_on(&app, &path), before, "the sheet is as it was");
        assert_eq!(revision(&app, &path), at);

        // The draft still lands as the person's own step.
        app.commit_active_timing_drafts();
        assert_eq!(stored_on(&app, &path), TYPED);
        undo(&mut app);
        assert_eq!(stored_on(&app, &path), STORED);
    }
}

/// (b) The list lands: the typed text is its own step under the agent's,
/// so one undo takes back the agent's edit and leaves the typed text.
#[test]
fn a_landed_agent_list_keeps_the_typed_source_as_its_own_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    let scale_before = diagram_on(&app, &path).scale_percent;
    type_source(&mut app, TYPED);
    let outcome = agent_list(&mut app, &path, json!([scale_150()]));
    assert!(!is_refused(&outcome), "{outcome:?}");
    assert_eq!(diagram_on(&app, &path).scale_percent, 150);
    assert_eq!(stored_on(&app, &path), TYPED);
    undo(&mut app);
    assert_eq!(diagram_on(&app, &path).scale_percent, scale_before);
    assert_eq!(stored_on(&app, &path), TYPED, "the agent's step only");
    undo(&mut app);
    assert_eq!(stored_on(&app, &path), STORED, "the draft was its own step");
}

/// #3615: a list whose only edit changes nothing lands in no group. The
/// typed text it landed first is the person's step, never reported as the
/// agent's group, so an agent undoing "its" group cannot take it back.
#[test]
fn an_agent_list_that_changes_nothing_reports_no_group_for_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    let scale = diagram_on(&app, &path).scale_percent;
    type_source(&mut app, TYPED);
    let same = json!({
        "id": "set_timing_diagram",
        "args": {"id": diagram_id().to_string(), "scale": scale}
    });
    let outcome = agent_list(&mut app, &path, json!([same]));
    assert!(!is_refused(&outcome), "{outcome:?}");
    assert_eq!(outcome.undo_group(), None, "{outcome:?}");
    assert_eq!(stored_on(&app, &path), TYPED, "the draft landed");
    undo(&mut app);
    assert_eq!(stored_on(&app, &path), STORED, "as its own plain step");
}

/// (c) A delete by ids in a list writes the typed text first, so the undo
/// of the delete brings the diagram back holding it.
#[test]
fn a_delete_in_an_agent_list_then_undo_gives_back_the_typed_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    let delete = json!({"id": "delete_selection", "args": {"ids": [diagram_id().to_string()]}});
    let outcome = agent_list(&mut app, &path, json!([delete]));
    assert!(!is_refused(&outcome), "{outcome:?}");
    assert_eq!(diagram_count(&app, &path), 0, "the diagram is deleted");
    undo(&mut app);
    assert_eq!(diagram_count(&app, &path), 1, "the delete is undone");
    assert_eq!(stored_on(&app, &path), TYPED);
    undo(&mut app);
    assert_eq!(stored_on(&app, &path), STORED, "the draft was its own step");
}

/// A list on another sheet lands the typed text of the sheet in view first,
/// as its own step there; the agent's edit stays on its own sheet.
#[test]
fn an_agent_list_on_another_sheet_lands_the_typed_source_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sheets = vec![
        ("other.snxsch", empty_sheet()),
        ("main.snxsch", sheet_with_diagram()),
    ];
    let (mut app, paths) = project_with(dir.path(), sheets);
    let (other, path) = (paths[0].clone(), paths[1].clone());
    select(&mut app, diagram_id());
    type_source(&mut app, TYPED);
    let junction = json!({"id": "place_junction", "args": {"at": [20.32, 20.32]}});
    app.begin_request_events();
    let outcome = agent_list(&mut app, &other, json!([junction]));
    assert!(!is_refused(&outcome), "{outcome:?}");
    assert_eq!(junctions(&app, &other), 1, "the agent's edit landed");
    assert_eq!(stored_on(&app, &path), TYPED, "the draft landed first");
    // #2326: the reply's events are the agent's, never the person's draft.
    let changed = [&other, &path].map(|sheet| sheet.display().to_string());
    let events = app.take_request_events(Status::Ran, &changed);
    let sheets: Vec<_> = events.iter().map(Event::document_path).collect();
    assert_eq!(sheets, [Some(other.clone())], "{events:?}");
    assert_eq!(field_text(&app).as_deref(), Some(TYPED));
    undo(&mut app);
    assert_eq!(stored_on(&app, &path), STORED, "as its own step");
    assert_eq!(junctions(&app, &other), 1, "the agent's sheet is untouched");
}

/// A list named on the child sheet with an edit of the top sheet, where the
/// person is typing: the typed text lands on top as its own step before
/// the agent's step there, and the revisions the agent read still hold.
#[test]
fn an_agent_list_editing_the_typing_sheet_through_an_edit_document_lands_it_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(&dir);
    let (top, kid): (PathBuf, PathBuf) = (
        dir.path().join("top.snxsch"),
        dir.path().join("child.snxsch"),
    );
    app.open_or_focus_sheet_path(kid.clone());
    app.open_or_focus_sheet_path(top.clone());
    let placed = answered(run_id(&mut app, "place_timing_diagram", &["at=60,60"]));
    let id = Uuid::parse_str(placed["id"].as_str().expect("an id")).expect("a uuid");
    select(&mut app, id);
    type_source(&mut app, TYPED);
    let (steps_before, junctions_before) = (
        app.document_state.engines[&top].undo_position(),
        junctions(&app, &top),
    );
    let top_text = top.display().to_string();
    let others = json!({ top_text.clone(): revision(&app, &top) });
    let junction = json!({"id": "place_junction", "args": {"at": [20, 20], "document": top_text}});
    let outcome = agent_list_with(&mut app, &kid, Some(others), json!([junction]));
    assert!(!is_refused(&outcome), "{outcome:?}");
    assert_eq!(junctions(&app, &top), junctions_before + 1);
    assert_eq!(stored_on(&app, &top), TYPED, "the draft landed");
    let steps = app.document_state.engines[&top].undo_position() - steps_before;
    assert_eq!(steps, 2, "the draft's step, then the agent's");
}

/// The operand placement on the sheet where the person is typing: the typed
/// text lands before the new diagram, as an undo step of its own.
#[test]
fn placing_a_diagram_from_operands_lands_the_typed_source_first() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = project_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    answered(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=101.6,101.6"],
    ));
    assert_eq!(diagram_count(&app, &path), 2);
    undo(&mut app);
    assert_eq!(diagram_count(&app, &path), 1, "the placement alone");
    assert_eq!(stored_on(&app, &path), TYPED);
    undo(&mut app);
    assert_eq!(stored_on(&app, &path), STORED, "the draft was its own step");
}

pub(super) const SAVED_WIDTH: f64 = 20.0;

pub(super) fn rect_width(app: &Signex, sheet: &Path) -> f64 {
    match &app.document_state.engines[sheet].document().drawings[0] {
        SchDrawing::Rect { start, end, .. } => (end.x - start.x).abs(),
        other => panic!("not a rectangle: {other:?}"),
    }
}

/// A project whose one sheet `main.snxsch` holds a rectangle
/// [`SAVED_WIDTH`] wide; the sheet's path and the rectangle's id.
pub(super) fn project_with_rect(dir: &Path) -> (Signex, PathBuf, Uuid) {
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
    let (app, paths) = project_with(dir, vec![("main.snxsch", sheet)]);
    (app, paths[0].clone(), rect_id)
}

/// A drawing value still being typed (a preview, no undo step yet) when a
/// refused list arrives: the sheet keeps the typed value as its own step,
/// marked unsaved, and the box's edit is ended with it.
#[test]
fn a_refused_agent_list_keeps_a_typed_drawing_value_as_its_own_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, rect_id) = project_with_rect(dir.path());
    app.document_state
        .engines
        .get_mut(&path)
        .expect("engine")
        .mark_saved();
    app.document_state.sync_history_dirty(&path);
    select(&mut app, rect_id);
    let typing = PanelMsg::DrawingFieldTyping(DrawingFieldId::RectWidth, "45".into());
    let _ = app.update(Message::Dock(DockMessage::Panel(typing)));
    assert_eq!(rect_width(&app, &path), 45.0, "the preview is shown");
    assert!(!app.document_state.engines[&path].can_undo(), "no step yet");
    assert!(!app.document_state.is_document_dirty(&path));
    let junction = json!({"id": "place_junction", "args": {"at": [20.32, 20.32]}});
    let outcome = agent_list(&mut app, &path, json!([junction, bad_step()]));
    assert_refused_by_the_unknown_id(&outcome, 2);
    assert_eq!(rect_width(&app, &path), 45.0, "the typed value stays");
    assert!(
        app.document_view.live_drawing_edit.is_none(),
        "the edit ended"
    );
    assert!(
        app.document_state.is_document_dirty(&path),
        "marked unsaved"
    );
    undo(&mut app);
    assert_eq!(rect_width(&app, &path), SAVED_WIDTH, "its own step");
}
