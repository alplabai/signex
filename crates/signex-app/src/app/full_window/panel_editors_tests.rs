//! #4039: a full-window surface hides the main window's docks, so entering
//! one commits what is being typed in their edit boxes, as a click elsewhere
//! does: a drawing's number box in Properties, an Object List cell and a
//! To-Do task. Text that cannot be applied keeps the surface out with a
//! notice. Under the surface a docked box takes no Esc, so the first Esc
//! leaves the surface.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{Translatable, ids};
use signex_types::schematic::{
    FillType, Point, SchDrawing, SchematicSheet, SelectedItem, SelectedKind, Symbol,
};
use uuid::Uuid;

use super::tests::{FOCUS, surface, with_focus};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::todo_panel::{TodoEdit, TodoMsg};
use crate::app::{EditMsg, InputMsg, Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::object_list::cell_edit::{CellEditMsg, ObjectColumn};
use crate::panels::object_list::model::{SheetLook, sheet_rows};
use crate::panels::{DrawingFieldId, ObjectListMsg, PanelKind, PanelMsg};

fn enter(app: &mut Signex) {
    let message = surface(app, FOCUS).enter_message();
    let _ = app.update(message);
}

fn press_escape(app: &mut Signex) {
    let window = app.ui_state.main_window_id;
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window }));
}

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

fn notices(app: &Signex) -> Vec<Translatable> {
    let shown = app.ui_state.toasts.shown();
    shown.iter().map(|toast| toast.text.clone()).collect()
}

// ── A drawing's number box in Properties ───────────────────────────────

/// `FOCUS` installed, Properties docked and a sheet in view with one
/// rectangle, 20 mm wide, selected.
fn app_with_a_drawing() -> (Signex, PathBuf) {
    let rect = SchDrawing::Rect {
        uuid: Uuid::now_v7(),
        start: Point::new(10.0, 10.0),
        end: Point::new(30.0, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    let id = rect.uuid();
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        drawings: vec![rect],
        ..Default::default()
    };
    let path = PathBuf::from("full-window-drawing.snxsch");
    let (app, _boot) = Signex::new();
    let mut app = with_focus(app);
    app.ui_state.first_run_tour_open = false;
    app.document_view.dock.show_panel(PanelKind::Properties);
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.mark_saved();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "drawing".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path.clone());
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(id, SelectedKind::Drawing)];
    app.update_selection_info();
    (app, path)
}

fn type_width(app: &mut Signex, text: &str) {
    panel(
        app,
        PanelMsg::DrawingFieldTyping(DrawingFieldId::RectWidth, text.into()),
    );
}

fn width_buffer(app: &Signex) -> Option<String> {
    let buffer = &app.document_view.panel_ctx.drawing_edit_buf;
    buffer.get(&DrawingFieldId::RectWidth).cloned()
}

fn rect_width(app: &Signex) -> f64 {
    let engine = app.document_state.active_engine().expect("engine");
    match &engine.document().drawings[0] {
        SchDrawing::Rect { start, end, .. } => (end.x - start.x).abs(),
        other => panic!("not a rectangle: {other:?}"),
    }
}

/// A width typed and previewed is committed as one undo step when the
/// surface comes up; under the surface the box takes no Esc.
#[test]
fn a_typed_drawing_value_commits_when_a_surface_comes_up() {
    let (mut app, path) = app_with_a_drawing();
    type_width(&mut app, "45");
    assert!(
        !app.document_state.engines[&path].can_undo(),
        "fixture: a preview, not an edit yet"
    );

    enter(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface is up");
    assert_eq!(rect_width(&app), 45.0, "the typed value is kept");
    assert!(app.document_view.live_drawing_edit.is_none(), "committed");
    assert_eq!(width_buffer(&app), None, "the box is done with");

    // Text in the hidden box (as a stray keystroke might leave) is not
    // what the first Esc answers.
    let buffer = &mut app.document_view.panel_ctx.drawing_edit_buf;
    buffer.insert(DrawingFieldId::RectWidth, "12".into());
    press_escape(&mut app);
    assert!(app.full_window_surface().is_none(), "the first Esc leaves");
    assert_eq!(width_buffer(&app).as_deref(), Some("12"), "kept");
    assert_eq!(rect_width(&app), 45.0);

    undo(&mut app);
    assert_eq!(rect_width(&app), 20.0, "one undo step");
}

/// Text the box refuses keeps the surface out, with a notice, and stays in
/// the box.
#[test]
fn a_drawing_value_the_box_refuses_keeps_the_surface_out() {
    let (mut app, path) = app_with_a_drawing();
    type_width(&mut app, "4x");
    assert!(
        DrawingFieldId::RectWidth.refuses("4x"),
        "fixture: refused text"
    );

    enter(&mut app);
    assert!(app.full_window_surface().is_none(), "not entered");
    assert_eq!(
        width_buffer(&app).as_deref(),
        Some("4x"),
        "the typing is kept"
    );
    assert_eq!(rect_width(&app), 20.0);
    assert!(!app.document_state.engines[&path].can_undo());
    assert_eq!(
        notices(&app),
        vec![Translatable::new(
            ids::WORKSPACE_LAYOUTS_FULL_WINDOW_FIELD_REFUSED
        )]
    );
}

// ── An Object List cell ────────────────────────────────────────────────

const PART: u128 = 1;

fn part_sheet() -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        symbols: vec![Symbol {
            uuid: Uuid::from_u128(PART),
            lib_id: "Device:R".into(),
            reference: "R1".into(),
            value: "10k".into(),
            position: Point::new(10.0, 10.0),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `FOCUS` installed, the Object List docked and listing a sheet in view.
fn app_with_an_object_list(dir: &Path) -> Signex {
    let (app, _boot) = Signex::new();
    let mut app = with_focus(app);
    app.ui_state.first_run_tour_open = false;
    app.document_view.dock.show_panel(PanelKind::ObjectList);
    let path = dir.join("main.snxsch");
    add_sheet_with(&mut app, &path, part_sheet());
    let rows = sheet_rows(&part_sheet(), &path, &SheetLook::default(), &|_: Uuid| None);
    app.ui_state.object_list.source.rows = Arc::new(rows);
    app
}

fn cell(app: &mut Signex, msg: CellEditMsg) {
    panel(app, PanelMsg::ObjectList(ObjectListMsg::CellEdit(msg)));
}

fn part_value(app: &Signex) -> String {
    let engine = app.document_state.active_engine().expect("engine");
    engine.document().symbols[0].value.clone()
}

/// A Value typed into a cell is written as one undo step when the surface
/// comes up; under the surface the hidden cell takes no Esc.
#[test]
fn a_typed_object_list_cell_commits_when_a_surface_comes_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_an_object_list(dir.path());
    let target = (app.ui_state.object_list.source.rows.iter())
        .find(|row| row.target.item.uuid == Uuid::from_u128(PART))
        .expect("the part's row")
        .target
        .clone();
    cell(
        &mut app,
        CellEditMsg::Opened {
            target,
            column: ObjectColumn::Value,
        },
    );
    cell(&mut app, CellEditMsg::DraftChanged("4k7".into()));
    let open = app.ui_state.object_list.editing.clone();
    assert!(open.is_some(), "fixture: the cell is open");

    enter(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface is up");
    assert!(
        app.ui_state.object_list.editing.is_none(),
        "the cell closed"
    );
    assert_eq!(part_value(&app), "4k7", "the typing is kept");

    app.ui_state.object_list.editing = open;
    press_escape(&mut app);
    assert!(app.full_window_surface().is_none(), "the first Esc leaves");
    assert!(
        app.ui_state.object_list.editing.is_some(),
        "the hidden cell took no Esc"
    );

    app.ui_state.object_list.editing = None;
    undo(&mut app);
    assert_eq!(part_value(&app), "10k", "one undo step");
}

// ── A To-Do task ───────────────────────────────────────────────────────

/// `FOCUS` installed, a project in view and its To-Do panel docked.
fn app_with_a_todo_panel(dir: &Path) -> Signex {
    let app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.to_string_lossy(),
        &["a_root.snxsch"],
    );
    let mut app = with_focus(app);
    app.ui_state.first_run_tour_open = false;
    app.open_project_tab(0);
    app.document_view.dock.show_panel(PanelKind::Todo);
    app
}

fn todo(app: &mut Signex, msg: TodoMsg) {
    panel(app, PanelMsg::Todo(msg));
}

fn task_texts(app: &Signex) -> Vec<String> {
    let tasks = app.document_state.projects[0].data.project_tasks();
    let tasks = tasks.expect("a readable list");
    tasks.into_iter().map(|task| task.text).collect()
}

/// A task's edited text is stored when the surface comes up; under the
/// surface the hidden box takes no Esc.
#[test]
fn a_typed_todo_task_is_stored_when_a_surface_comes_up() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_todo_panel(dir.path());
    todo(&mut app, TodoMsg::DraftChanged("Check R4".into()));
    todo(&mut app, TodoMsg::AddSubmitted);
    let id = app.document_state.projects[0]
        .data
        .project_tasks()
        .expect("a readable list")[0]
        .id;
    todo(&mut app, TodoMsg::EditStarted(id));
    todo(&mut app, TodoMsg::EditChanged("Check R4 and R5".into()));
    assert!(
        app.todo_edit_in_view().is_some(),
        "fixture: the box is open"
    );

    enter(&mut app);
    assert!(app.full_window_surface().is_some(), "the surface is up");
    assert!(app.ui_state.todo.editing.is_none(), "the box closed");
    assert_eq!(task_texts(&app), vec!["Check R4 and R5".to_string()]);

    app.ui_state.todo.editing = Some(TodoEdit {
        project: app.document_state.projects[0].id,
        id,
        text: "typed under the surface".into(),
    });
    press_escape(&mut app);
    assert!(app.full_window_surface().is_none(), "the first Esc leaves");
    assert!(
        app.ui_state.todo.editing.is_some(),
        "the hidden box took no Esc"
    );
}

/// A task text the project refuses (empty) keeps the surface out with a
/// notice, and the box keeps it.
#[test]
fn a_todo_text_the_project_refuses_keeps_the_surface_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_a_todo_panel(dir.path());
    todo(&mut app, TodoMsg::DraftChanged("Check R4".into()));
    todo(&mut app, TodoMsg::AddSubmitted);
    let id = app.document_state.projects[0]
        .data
        .project_tasks()
        .expect("a readable list")[0]
        .id;
    todo(&mut app, TodoMsg::EditStarted(id));
    todo(&mut app, TodoMsg::EditChanged(String::new()));

    enter(&mut app);
    assert!(app.full_window_surface().is_none(), "not entered");
    assert!(app.ui_state.todo.editing.is_some(), "the box stays open");
    assert_eq!(task_texts(&app), vec!["Check R4".to_string()]);
    assert_eq!(
        notices(&app),
        vec![Translatable::new(
            ids::WORKSPACE_LAYOUTS_FULL_WINDOW_TASK_REFUSED
        )]
    );
}
