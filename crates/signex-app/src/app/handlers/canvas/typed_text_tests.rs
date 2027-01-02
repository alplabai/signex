//! #4571: text typed in place and not entered yet is on its own sheet before
//! another document comes into view and before a close or a quit asks what is
//! unsaved. Refused text stays in the editor.

use std::path::{Path, PathBuf};

use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, SelectedKind, Symbol};
use uuid::Uuid;

use crate::app::handlers::document_files::new_project::NewProjectPlan;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{EditMsg, Message, Signex, TextEditState, WindowKind};
use crate::canvas::CanvasEvent;
use crate::tab_bar::TabMessage;
use crate::task_driver::TaskDriver;

const LABEL: Uuid = Uuid::from_u128(0x4571);

fn labelled(locked: bool) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        labels: vec![Label {
            uuid: LABEL,
            locked,
            ..Label::new("CLK", Point::new(20.0, 100.0), LabelType::Net)
        }],
        ..Default::default()
    }
}

/// Sheets `a`, with the label, and `b` open in the main window, `a` in view,
/// both clean.
fn two_sheets(locked: bool) -> (tempfile::TempDir, Signex, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    let blank = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        ..Default::default()
    };
    add_sheet_with(&mut app, &a, labelled(locked));
    add_sheet_with(&mut app, &b, blank);
    app.document_state.mark_document_clean(&a);
    app.document_state.mark_document_clean(&b);
    tab(&mut app, TabMessage::Select(0));
    assert_eq!(app.sheet_in_view(), Some(a.as_path()), "fixture");
    (dir, app, a, b)
}

fn tab(app: &mut Signex, msg: TabMessage) {
    let window_id = app.ui_state.main_window_id.expect("main window");
    let task = app.update(Message::Tab { window_id, msg });
    settle(app, task);
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    (TaskDriver::new().settle(app, task)).expect("the tasks settle");
}

/// The editor open on the label of `sheet` with `CLK2` typed over `CLK`.
fn type_on(app: &mut Signex, sheet: &Path) {
    app.interaction_state.editing_text = Some(TextEditState {
        uuid: LABEL,
        kind: SelectedKind::Label,
        text: "CLK2".into(),
        original_text: "CLK".into(),
        world_x: 20.0,
        world_y: 100.0,
        sheet: Some(sheet.to_path_buf()),
        placement: None,
    });
}

fn typed(app: &Signex) -> Option<&str> {
    (app.interaction_state.editing_text.as_ref()).map(|edit| edit.text.as_str())
}

fn label(app: &Signex, sheet: &Path) -> String {
    let engine = &app.document_state.engines[sheet];
    engine.document().labels[0].text.clone()
}

fn assert_applied(app: &Signex, sheet: &Path) {
    assert_eq!(label(app, sheet), "CLK2", "on its own sheet");
    assert_eq!(typed(app), None, "the editor closed");
    assert!(app.document_state.is_document_dirty(sheet), "unsaved");
}

fn assert_held(app: &Signex, sheet: &Path) {
    assert_eq!(typed(app), Some("CLK2"), "the text stays in its editor");
    assert_eq!(label(app, sheet), "CLK", "nothing written");
}

#[test]
fn a_tab_change_applies_the_typed_text_as_one_undo_step() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);

    tab(&mut app, TabMessage::Select(1));
    assert_applied(&app, &a);

    tab(&mut app, TabMessage::Select(0));
    let task = app.update(Message::Edit(EditMsg::Undo));
    settle(&mut app, task);
    assert_eq!(label(&app, &a), "CLK", "one undo step, as Enter makes");
    assert!(!app.document_state.engines[&a].can_undo(), "and no more");
}

#[test]
fn opening_a_file_applies_the_typed_text_to_the_sheet_that_was_in_view() {
    let (dir, mut app, a, _b) = two_sheets(false);
    let c = dir.path().join("c.snxsch");
    signex_engine::Engine::new_with_path(SchematicSheet::default(), Some(c.clone()))
        .expect("engine")
        .save()
        .expect("write the sheet");
    type_on(&mut app, &a);

    let task = app.open_path_reported(c.clone()).expect("it opens");
    settle(&mut app, task);

    assert!(app.has_tab_for(&c), "opened");
    assert_applied(&app, &a);
}

#[test]
fn a_refused_open_leaves_the_editor_and_its_text() {
    let (dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);

    let refused = app.open_path_reported(dir.path().join("notes.unknown"));

    assert!(refused.is_err(), "no such kind of file");
    assert_held(&app, &a);
}

#[test]
fn a_new_project_applies_the_typed_text_first() {
    let (dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);

    let path = dir.path().join("fresh").join("fresh.snxprj");
    std::fs::create_dir(dir.path().join("fresh")).expect("folder");
    let task = app.start_new_project(path, NewProjectPlan::default());
    settle(&mut app, task.expect("it starts"));

    assert_eq!(label(&app, &a), "CLK2");
    assert_eq!(typed(&app), None);
}

/// Opening a dialog ends the editor as a click outside it does.
#[test]
fn the_new_project_dialog_applies_the_typed_text() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);
    let task = app.open_new_project_dialog();
    settle(&mut app, task);
    assert_applied(&app, &a);
}

#[test]
fn closing_the_tab_applies_the_typed_text_and_parks_the_sheet_unsaved() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);

    tab(&mut app, TabMessage::CloseClicked(0));

    assert!(!app.has_tab_for(&a), "closed");
    assert_applied(&app, &a);
}

#[test]
fn closing_the_tab_waits_for_text_the_sheet_refuses() {
    let (_dir, mut app, a, _b) = two_sheets(true);
    type_on(&mut app, &a);

    tab(&mut app, TabMessage::CloseClicked(0));

    assert!(app.has_tab_for(&a), "the tab stays");
    assert_held(&app, &a);
    assert!(app.document_view.error_notice.is_some(), "and says why");
}

#[test]
fn the_quit_prompt_counts_the_sheet_with_typed_text() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);

    let _task = app.handle_app_quit_requested();

    let confirm = app.ui_state.app_quit_confirm.as_ref().expect("a prompt");
    assert!(confirm.dirty_paths.contains(&a), "the sheet is listed");
    assert_applied(&app, &a);
}

#[test]
fn a_quit_waits_for_text_the_sheet_refuses() {
    let (_dir, mut app, a, _b) = two_sheets(true);
    type_on(&mut app, &a);

    let _task = app.handle_app_quit_requested();

    assert!(app.ui_state.app_quit_confirm.is_none(), "not asked yet");
    assert_held(&app, &a);
    assert!(app.document_view.error_notice.is_some(), "and says why");
}

/// Text a sheet refused waits behind the other tab: a click, Esc or an undo
/// there neither drops it nor is swallowed by it.
#[test]
fn refused_text_waits_for_its_sheet_to_be_shown_again() {
    let (_dir, mut app, a, b) = two_sheets(true);
    type_on(&mut app, &a);

    tab(&mut app, TabMessage::Select(1));
    assert_eq!(app.sheet_in_view(), Some(b.as_path()), "the tab changed");
    assert_held(&app, &a);

    let click = CanvasEvent::Clicked {
        world_x: 150.0,
        world_y: 40.0,
    };
    let _ = app.update(Message::CanvasEvent(click));
    app.clear_transient_schematic_tool_state();
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_held(&app, &a);

    tab(&mut app, TabMessage::Select(0));
    assert_held(&app, &a);
    app.clear_transient_schematic_tool_state();
    assert_eq!(typed(&app), None, "Esc on its own sheet drops it");
}

/// An editor in an undocked window is not part of the main window's view, and
/// its text is unsaved work like any other at a quit.
#[test]
fn text_in_an_undocked_window_stays_until_the_quit_looks_for_it() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    tab(&mut app, TabMessage::Select(1));
    let window = iced::window::Id::unique();
    let kind = WindowKind::UndockedTab {
        path: a.clone(),
        title: "a".into(),
    };
    app.ui_state.windows.insert(window, kind);
    (app.interaction_state.canvases).insert(window, crate::canvas::CanvasSlot::new());
    type_on(&mut app, &a);

    let task = app.open_path_reported(a.with_file_name("b.snxsch"));
    settle(&mut app, task.expect("its tab is open"));
    assert_held(&app, &a);

    let _task = app.handle_app_quit_requested();
    assert_applied(&app, &a);
}

/// Project `ProjectA` with the one sheet `sheet`, open and in view.
fn project_with(sheet: SchematicSheet) -> (Signex, PathBuf, crate::app::ProjectId) {
    use crate::app::handlers::menu::export::tests as fx;
    let mut app = fx::app_workspace("/w/p", &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    let path = PathBuf::from("/w/p/top.snxsch");
    fx::open_with(&mut app.document_state, &path, sheet);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "top".into(),
        path: path.clone(),
        project_id: Some(id),
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    (app, path, id)
}

#[test]
fn closing_the_project_asks_about_the_sheet_with_typed_text() {
    use crate::app::{ContextMenuMsg, ProjectMsg, ProjectTreeAction};
    let (mut app, sheet, id) = project_with(labelled(false));
    type_on(&mut app, &sheet);

    let close = ProjectTreeAction::CloseProject(vec![id.to_string()]);
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        close,
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _ = app.update(Message::Project(ProjectMsg::CloseRefsResolved {
        project_id: id,
        result,
    }));

    let prompt = (app.ui_state.project_close_confirm.as_ref()).expect("a prompt");
    assert!(prompt.dirty_paths.contains(&sheet), "the sheet is listed");
    assert_applied(&app, &sheet);
}

/// A power rail is renamed once its project has been read: what asked for
/// the unsaved work is told to come back, and the name is not dropped.
#[test]
fn a_rail_name_still_being_applied_holds_what_asked() {
    let port = Symbol {
        uuid: LABEL,
        lib_id: "power:bar".into(),
        value: "+3V3".into(),
        is_power: true,
        ..Default::default()
    };
    let (mut app, sheet, _id) = project_with(SchematicSheet {
        uuid: Uuid::now_v7(),
        symbols: vec![port],
        ..Default::default()
    });
    type_on(&mut app, &sheet);
    let edit = app.interaction_state.editing_text.as_mut().expect("open");
    edit.kind = SelectedKind::SymbolValField;
    edit.original_text = "+3V3".into();
    edit.text = "+5V".into();

    assert!(!app.settle_text_edit_on(&sheet), "the caller holds");

    assert_eq!(app.document_state.rail_rename.queue.len(), 1, "queued");
    assert!(app.document_view.error_notice.is_some(), "and says why");
}
