//! #4571: text typed in place and not entered yet is on its own sheet before
//! another document comes into view and before a close or a quit asks what is
//! unsaved. Refused text stays in the editor.

use std::path::{Path, PathBuf};

use signex_types::schematic::{
    InstancePath, Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol,
};
use uuid::Uuid;

use crate::app::command::enablement::is_enabled;
use crate::app::handlers::detached_modals::tests as dialogs;
use crate::app::handlers::document_files::new_project::NewProjectPlan;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::rail_rename::RailRename;
use crate::app::state::ModalId;
use crate::app::{
    EditMsg, InputMsg, Message, SheetNumberingMsg, Signex, TextEditState, WindowKind,
};
use crate::canvas::CanvasEvent;
use crate::keymap::AppCommandId;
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
fn the_save_project_as_dialog_applies_the_typed_text() {
    let (mut app, sheet, id) = project_with(labelled(false));
    type_on(&mut app, &sheet);
    let _checks = app.open_save_project_as(Some(id));
    assert!(app.ui_state.save_project_as.is_some(), "the dialog opened");
    assert_applied(&app, &sheet);
}

#[test]
fn the_assign_footprints_dialog_applies_the_typed_text() {
    let (mut app, sheet, _id) = project_with(labelled(false));
    type_on(&mut app, &sheet);
    let _reading = app.open_assign_footprints(Vec::new());
    let is_open = app.ui_state.assign_footprints.is_some();
    assert!(is_open, "the dialog opened");
    assert_applied(&app, &sheet);
}

#[test]
fn the_sheet_numbering_dialog_applies_the_typed_text() {
    let (mut app, sheet, _id) = project_with(labelled(false));
    type_on(&mut app, &sheet);
    let _reading = app.update(Message::from(SheetNumberingMsg::Requested));
    assert!(app.ui_state.sheet_numbering.is_some(), "the dialog opened");
    assert_applied(&app, &sheet);
}

/// Every confirm that locks the windows comes through here.
#[test]
fn a_confirm_that_locks_the_windows_applies_the_typed_text() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    app.ui_state.main_window_opened = true;
    app.ui_state.first_run_tour_open = false;
    let _ = app.sync_detached_modals();
    assert!(!app.ui_state.lock_unfocused, "fixture: nothing locks yet");
    assert!(!app.document_state.is_document_dirty(&a), "fixture");
    type_on(&mut app, &a);

    dialogs::open(&mut app, ModalId::RenameDialog);
    let _ = app.sync_detached_modals();

    assert!(app.ui_state.lock_unfocused, "the confirm locks");
    assert_applied(&app, &a);
}

/// A reload or a recovery restore of the sheet in view drops what pointed
/// into it, not the text another sheet refused.
#[test]
fn a_replaced_sheet_in_view_leaves_the_text_typed_on_another() {
    let (_dir, mut app, a, b) = two_sheets(true);
    type_on(&mut app, &a);
    tab(&mut app, TabMessage::Select(1));
    assert_eq!(app.sheet_in_view(), Some(b.as_path()), "fixture");
    assert_held(&app, &a);

    app.discard_state_of_replaced_engine();

    assert_held(&app, &a);
}

/// A sheet that opens after a newer request has its placement recorded while
/// another sheet stays in view (`finish_sheet_open`).
#[test]
fn a_placement_recorded_for_another_sheet_leaves_the_text_typed_in_view() {
    let (_dir, mut app, a, b) = two_sheets(false);
    type_on(&mut app, &a);
    assert_eq!(app.sheet_in_view(), Some(a.as_path()), "fixture");
    let placements = &app.document_view.tab_placements;
    assert!(placements.get(&b).is_none(), "fixture");

    let placement = InstancePath::from_chain(vec![Uuid::from_u128(1)]);
    app.record_descent_placement(b.clone(), Some(placement.clone()));

    let placements = &app.document_view.tab_placements;
    assert_eq!(placements.get(&b), Some(&placement), "recorded");
    assert_held(&app, &a);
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
    let _window = undock(&mut app, &a);
    type_on(&mut app, &a);

    let task = app.open_path_reported(a.with_file_name("b.snxsch"));
    settle(&mut app, task.expect("its tab is open"));
    assert_held(&app, &a);

    let _task = app.handle_app_quit_requested();
    assert_applied(&app, &a);
}

/// Sheet `a` in a window of its own, `b` in view in the main one.
fn undock(app: &mut Signex, a: &Path) -> iced::window::Id {
    tab(app, TabMessage::Select(1));
    let window = iced::window::Id::unique();
    let kind = WindowKind::UndockedTab {
        path: a.to_path_buf(),
        title: "a".into(),
    };
    app.ui_state.windows.insert(window, kind);
    (app.interaction_state.canvases).insert(window, crate::canvas::CanvasSlot::new());
    window
}

fn press_esc(app: &mut Signex, window: Option<iced::window::Id>) {
    app.ui_state.first_run_tour_open = false;
    let task = app.update(Message::Input(InputMsg::EscapePressed { window }));
    settle(app, task);
}

/// Cancelled text is not written by a later quit.
#[test]
fn esc_in_an_undocked_window_drops_the_text_typed_there() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    let window = undock(&mut app, &a);
    type_on(&mut app, &a);

    press_esc(&mut app, Some(window));
    assert_eq!(typed(&app), None, "dropped");

    let _task = app.handle_app_quit_requested();
    assert_eq!(label(&app, &a), "CLK", "nothing written");
    assert!(!app.document_state.is_document_dirty(&a));
}

#[test]
fn esc_leaves_the_text_typed_in_another_window() {
    let (_dir, mut app, a, b) = two_sheets(false);
    let window = undock(&mut app, &a);
    let main = app.ui_state.main_window_id;

    type_on(&mut app, &a);
    press_esc(&mut app, main);
    assert_held(&app, &a);

    // The other way round: typed in the main window, Esc in the undocked one.
    type_on(&mut app, &b);
    press_esc(&mut app, Some(window));
    assert_eq!(typed(&app), Some("CLK2"), "still open");
    press_esc(&mut app, main);
    assert_eq!(typed(&app), None, "its own window drops it");
}

#[test]
fn a_renamed_sheet_takes_its_typed_text_along() {
    let (dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);
    let moved = dir.path().join("moved.snxsch");

    app.rekey_document(&a, &moved);

    assert_eq!(app.sheet_of_typed_text().as_ref(), Some(&moved));
    assert!(app.settle_text_edit_on(&moved));
    assert_applied(&app, &moved);
}

#[test]
fn save_as_takes_the_typed_text_along() {
    let (dir, mut app, a, _b) = two_sheets(false);
    type_on(&mut app, &a);
    let saved_as = dir.path().join("saved-as.snxsch");

    assert!(app.rekey_active_schematic(saved_as.clone(), |_| false));

    assert_eq!(app.sheet_of_typed_text().as_ref(), Some(&saved_as));
    assert!(app.settle_text_edit_on(&saved_as));
    assert_applied(&app, &saved_as);
}

/// A rail's new name that waits for its project on `sheet`, as one typed in
/// Properties does.
fn queue_rail_name(app: &mut Signex, sheet: &Path) {
    let rename = RailRename::new(sheet.into(), LABEL, "+3V3".into(), "+5V".into());
    app.document_state.rail_rename.queue.push_back(rename);
}

#[test]
fn save_as_takes_a_waiting_rail_name_along() {
    let (dir, mut app, a, _b) = two_sheets(false);
    queue_rail_name(&mut app, &a);
    let saved_as = dir.path().join("saved-as.snxsch");

    assert!(app.rekey_active_schematic(saved_as.clone(), |_| false));

    let queue = &app.document_state.rail_rename.queue;
    let sheets: Vec<&Path> = queue.iter().map(|r| r.sheet.as_path()).collect();
    assert_eq!(sheets, [saved_as.as_path()]);
}

/// Only a name typed on the sheet holds a close (#4571); one typed in
/// Properties goes with its sheet, as before (#3320).
#[test]
fn a_rail_name_typed_in_properties_holds_no_close() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    queue_rail_name(&mut app, &a);
    assert!(app.settle_text_edit_on(&a), "nothing holds");

    tab(&mut app, TabMessage::CloseClicked(0));

    assert!(!app.has_tab_for(&a), "closed");
}

#[test]
fn typed_text_alone_enables_save_all() {
    let (_dir, mut app, a, _b) = two_sheets(false);
    let save_all = AppCommandId::new("save_all").expect("a command id");
    assert!(
        !is_enabled(&save_all, &app.command_context(None)),
        "nothing unsaved yet"
    );
    type_on(&mut app, &a);
    assert!(is_enabled(&save_all, &app.command_context(None)));
}

/// Text that waits behind a tab turns the net hover off on its own sheet only.
#[test]
fn the_net_hover_is_off_only_on_the_sheet_edited_in_place() {
    let (_dir, mut app, a, b) = two_sheets(true);
    app.ui_state.net_hover_enabled = true;
    type_on(&mut app, &a);
    let hit = Some(SelectedItem::new(LABEL, SelectedKind::Label));

    app.observe_net_hover(hit, (20.0, 100.0));
    assert!(app.document_view.net_nav.hover.candidate.is_none(), "on a");

    tab(&mut app, TabMessage::Select(1));
    assert_held(&app, &a);
    app.observe_net_hover(hit, (20.0, 100.0));
    let candidate = app.document_view.net_nav.hover.candidate.as_ref();
    assert_eq!(candidate.map(|c| &c.sheet), Some(&b), "on b");
}

/// Project `ProjectA` with the one sheet `sheet`, open, in view and clean.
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
    app.document_state.mark_document_clean(&path);
    assert!(!app.document_state.is_document_dirty(&path), "fixture");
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

/// Close Project also drops a saved sheet that only sits in the project's
/// folder: opened on its own, listed by no project, its tab of no project.
/// With the text applied it is unsaved, so it stays open.
#[test]
fn closing_the_project_keeps_text_typed_on_a_sheet_it_does_not_list() {
    use crate::app::handlers::menu::export::tests as fx;
    use crate::app::{ContextMenuMsg, ProjectMsg, ProjectTreeAction};
    let (mut app, _listed, id) = project_with(labelled(false));
    let loose = PathBuf::from("/w/p/loose.snxsch");
    fx::open_with(&mut app.document_state, &loose, labelled(false));
    (app.document_state).mark_installed_engine_saved(&loose, true);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "loose".into(),
        path: loose.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 1;
    app.document_state.active_path = Some(loose.clone());
    assert!(app.document_state.document_project(&loose).is_none());
    assert!(!app.document_state.is_document_dirty(&loose), "fixture");
    type_on(&mut app, &loose);

    let close = ProjectTreeAction::CloseProject(vec![id.to_string()]);
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        close,
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _ = app.update(Message::Project(ProjectMsg::CloseRefsResolved {
        project_id: id,
        result,
    }));

    let docs = &app.document_state;
    assert!(docs.project_by_id(id).is_none(), "the project closed");
    let is_open = docs.tabs.iter().any(|tab| tab.path == loose);
    assert!(is_open, "a sheet with unsaved work stays open");
    assert_applied(&app, &loose);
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

    // Asked again with the editor closed, waiting and then running.
    assert!(!app.settle_text_edit_on(&sheet), "still queued");
    let _read = app.start_rail_rename();
    assert!(app.document_state.rail_rename.running.is_some(), "fixture");
    app.document_view.error_notice = None;
    let _task = app.handle_app_quit_requested();
    assert!(app.ui_state.app_quit_confirm.is_none(), "the quit holds");
    assert!(app.document_view.error_notice.is_some(), "and says why");

    app.document_state.rail_rename.running = None;
    assert!(app.settle_text_edit_on(&sheet), "done: nothing holds");
}
