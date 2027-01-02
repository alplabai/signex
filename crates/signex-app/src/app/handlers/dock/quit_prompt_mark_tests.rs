//! Discard All on the Exit confirm asks again for an edit made behind it,
//! with no keyboard shortcuts write to wait for (#3996): a value still typed
//! in a Properties box, a further edit to a Component row it lists. With no
//! edit since, Discard All exits without asking a second time.

use std::path::{Path, PathBuf};

use signex_library::{ParamValue, RowId};
use signex_types::schematic::{
    FillType, Point, SchDrawing, SchematicSheet, SelectedItem, SelectedKind,
};

use crate::app::{
    ComponentEditorTab, Message, ProjectCloseChoice, ProjectMsg, Signex, TabInfo, TabKind,
    WindowMsg,
};
use crate::config_root::isolated::IsolatedConfigRoot;
use crate::dock::DockMessage;
use crate::library::messages::{EditorMsg, LibraryMessage};
use crate::library::state::{ComponentPreviewState, EditorAddress};
use crate::panels::{DrawingFieldId, PanelMsg};
use crate::task_driver::TaskDriver;

pub(super) fn quit() -> Message {
    Message::Window(WindowMsg::QuitRequested)
}

pub(super) fn discard_all() -> Message {
    Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::DiscardAll))
}

pub(super) fn panel(msg: PanelMsg) -> Message {
    Message::Dock(DockMessage::Panel(msg))
}

/// A booted app with its main window open and a saved sheet with one
/// rectangle open in the active tab, the rectangle selected.
pub(super) fn booted_with_a_sheet_open(dir: &Path) -> (TaskDriver, Signex, PathBuf) {
    let (mut app, boot) = Signex::new();
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, boot).expect("boot settled");
    assert!(app.ui_state.main_window_opened, "fixture: the main window");
    app.ui_state.first_run_tour_open = false;
    let path = open_sheet_with_a_rect(&mut app, &dir.join("quit-prompt.snxsch"));
    (driver, app, path)
}

/// Open a saved sheet with one rectangle at `path` in a new active tab, the
/// rectangle selected.
fn open_sheet_with_a_rect(app: &mut Signex, path: &Path) -> PathBuf {
    let path = path.to_path_buf();
    let rect = SchDrawing::Rect {
        uuid: uuid::Uuid::now_v7(),
        start: Point::new(10.0, 10.0),
        end: Point::new(30.0, 20.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    let id = rect.uuid();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        drawings: vec![rect],
        ..Default::default()
    };
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.mark_saved();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "quit-prompt".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path.clone());
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(id, SelectedKind::Drawing)];
    app.update_selection_info();
    path
}

/// Edit the rectangle's width and leave the box, then quit: the Exit
/// confirm lists the sheet.
pub(super) fn edit_then_quit(driver: &mut TaskDriver, app: &mut Signex, path: &Path) {
    let field = DrawingFieldId::RectWidth;
    let _ = app.update(panel(PanelMsg::DrawingFieldTyping(field, "25".into())));
    let _ = app.update(panel(PanelMsg::DrawingFieldLeft(field)));
    assert!(
        app.document_state.is_document_dirty(path),
        "fixture: unsaved"
    );
    driver.send(app, quit()).expect("the quit asked");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the Exit confirm is up");
    assert!(confirm.dirty_paths.iter().any(|p| p == path));
}

fn rect_width(app: &Signex, path: &Path) -> f64 {
    let engine = &app.document_state.engines[path];
    match &engine.document().drawings[0] {
        SchDrawing::Rect { start, end, .. } => (end.x - start.x).abs(),
        other => panic!("fixture: a rectangle, got {other:?}"),
    }
}

/// Discard All with nothing edited behind the confirm exits at once.
#[test]
fn discard_all_with_no_edit_behind_the_confirm_exits() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    edit_then_quit(&mut driver, &mut app, &path);

    let discard = app.update(discard_all());
    driver.settle(&mut app, discard).expect("the quit settled");

    assert!(driver.has_exited(), "Discard All exits");
    assert!(app.ui_state.app_quit_confirm.is_none(), "asked again");
}

/// A value only typed (never left) behind the confirm, in the sheet it
/// lists: Discard All commits it, asks again, and the next Discard All exits.
#[test]
fn discard_all_asks_again_for_a_value_still_typed_behind_the_confirm() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, path) = booted_with_a_sheet_open(dir.path());
    edit_then_quit(&mut driver, &mut app, &path);

    let typing = PanelMsg::DrawingFieldTyping(DrawingFieldId::RectWidth, "45".into());
    let _ = app.update(panel(typing));
    let discard = app.update(discard_all());
    driver
        .settle(&mut app, discard)
        .expect("Discard All settled");

    assert!(!driver.has_exited(), "the quit exited and lost the value");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm asks again");
    assert!(confirm.dirty_paths.iter().any(|p| p == &path));
    assert!(app.ui_state.quit_confirm_refreshed);
    assert!(
        (rect_width(&app, &path) - 45.0).abs() < 1e-9,
        "the typed value was committed"
    );

    let discard = app.update(discard_all());
    driver.settle(&mut app, discard).expect("the quit settled");
    assert!(driver.has_exited(), "no edit since: Discard All exits");
}

/// A value only typed behind the confirm into a sheet that was saved, so
/// the confirm does not list it: the preview leaves the sheet clean, and
/// only the commit Discard All makes shows it. Discard All asks again,
/// lists the sheet, and its history holds the step.
#[test]
fn discard_all_asks_again_for_a_value_typed_in_a_saved_sheet() {
    let _root = IsolatedConfigRoot::new();
    let dir = tempfile::tempdir().unwrap();
    let (mut driver, mut app, listed) = booted_with_a_sheet_open(dir.path());
    let typed_in = open_sheet_with_a_rect(&mut app, &dir.path().join("saved.snxsch"));
    app.document_state.mark_document_dirty(&listed);
    driver.send(&mut app, quit()).expect("the quit asked");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the Exit confirm is up");
    assert_eq!(confirm.dirty_paths, vec![listed.clone()]);

    let typing = PanelMsg::DrawingFieldTyping(DrawingFieldId::RectWidth, "45".into());
    let _ = app.update(panel(typing));
    assert!(
        !app.document_state.is_document_dirty(&typed_in),
        "fixture: a typed value alone leaves the sheet clean"
    );
    let discard = app.update(discard_all());
    driver
        .settle(&mut app, discard)
        .expect("Discard All settled");

    assert!(!driver.has_exited(), "the quit exited and lost the value");
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm asks again");
    assert!(confirm.dirty_paths.iter().any(|p| p == &typed_in));
    assert!(app.ui_state.quit_confirm_refreshed);
    assert!(
        app.document_state.is_document_dirty(&typed_in),
        "the typed value is an unsaved step of the sheet"
    );
    assert!(
        (rect_width(&app, &typed_in) - 45.0).abs() < 1e-9,
        "the typed value was committed"
    );

    let discard = app.update(discard_all());
    driver.settle(&mut app, discard).expect("the quit settled");
    assert!(driver.has_exited(), "no edit since: Discard All exits");
}

const FIELD: &str = "tcr";

/// An app with its main window marked open and one clean Component row in
/// a tab, its `tcr` number parameter holding text that does not parse: the
/// row has unsaved work.
fn app_with_an_unsaved_row() -> (Signex, EditorAddress) {
    let (mut app, _task) = Signex::new();
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.main_window_opened = true;
    app.ui_state.first_run_tour_open = false;
    let lib = std::env::temp_dir()
        .join(format!("snx-3996-{}", uuid::Uuid::now_v7().simple()))
        .join("lib.snxlib");
    let mut row = crate::library::component_preview::test_row();
    row.parameters.insert(FIELD.into(), ParamValue::Number(1.0));
    let row_id = RowId(row.row_id);
    let mut editor = ComponentPreviewState::from_row(row);
    editor
        .gui
        .params_edit_buf
        .insert(FIELD.into(), "1.2.3".into());
    let address = EditorAddress::new(lib.clone(), "parts".into(), row_id);
    app.open_row_editor(address.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "U1".into(),
        path: address.synthetic_tab_path(),
        project_id: None,
        kind: TabKind::ComponentEditor(ComponentEditorTab {
            library_path: lib,
            table: "parts".into(),
            row_id,
        }),
    });
    (app, address)
}

fn row_event(address: &EditorAddress, msg: EditorMsg) -> Message {
    Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg,
    })
}

/// A further edit behind the confirm to a Component row it already lists:
/// Discard All asks again, and the next Discard All closes the window.
#[test]
fn discard_all_asks_again_for_a_further_edit_to_a_listed_row() {
    let (mut app, address) = app_with_an_unsaved_row();
    let _ = app.update(quit());
    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("fixture: the Exit confirm is up");
    assert_eq!(confirm.dirty_rows, vec![address.clone()]);

    let set = EditorMsg::ParamSetText {
        name: "note".into(),
        value: "edited behind the confirm".into(),
    };
    let _ = app.update(row_event(&address, set));
    let _ = app.update(discard_all());

    let confirm = app.ui_state.app_quit_confirm.as_ref();
    let confirm = confirm.expect("the Exit confirm asks again");
    assert_eq!(confirm.dirty_rows, vec![address.clone()]);
    assert!(app.ui_state.quit_confirm_refreshed);
    let edited = &app.document_state.row_drafts[&address].row.parameters;
    assert!(edited.contains_key("note"), "the edit is kept");

    let close = app.update(discard_all());
    assert!(app.ui_state.app_quit_confirm.is_none(), "no edit since");
    assert!(close.units() > 0, "Discard All closes the main window");
}
