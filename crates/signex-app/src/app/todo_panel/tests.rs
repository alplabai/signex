//! #3505 — the To-Do panel driven through its messages: add, edit, check
//! off and delete are each one undo step and mark the project dirty; the
//! tasks survive a save of the project and a read of its file; a link to
//! the selection, and one whose object is gone; a link outside the project
//! opens nothing; Esc puts an edited text back.

use std::path::PathBuf;

use signex_types::project::{SNXPRJ_FORMAT_TASKS, parse_project};
use signex_types::schematic::{
    Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind,
};
use uuid::Uuid;

use super::{TodoMsg, TodoStatus};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{EditMsg, Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::{PanelKind, PanelMsg};

pub(super) const SHEET: &str = "a_root.snxsch";

pub(super) fn app(dir: &std::path::Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &[SHEET]);
    app.ui_state.first_run_tour_open = false;
    // The Project tab shows the project's history, so Ctrl+Z steps it.
    app.open_project_tab(0);
    app.document_view.dock.show_panel(PanelKind::Todo);
    app
}

pub(super) fn send(app: &mut Signex, msg: TodoMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::Todo(msg))));
}

pub(super) fn add(app: &mut Signex, text: &str) {
    send(app, TodoMsg::DraftChanged(text.into()));
    send(app, TodoMsg::AddSubmitted);
}

/// The tasks as stored: text and done flag, in list order.
fn stored(app: &Signex) -> Vec<(String, bool)> {
    app.document_state.projects[0]
        .data
        .project_tasks()
        .unwrap()
        .into_iter()
        .map(|task| (task.text, task.done))
        .collect()
}

fn first_id(app: &Signex) -> u64 {
    app.document_state.projects[0].data.project_tasks().unwrap()[0].id
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

fn dirty(app: &Signex) -> bool {
    let path = &app.document_state.projects[0].path;
    app.document_state.is_document_dirty(path)
}

#[test]
fn add_edit_check_and_delete_are_each_one_undo_step() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    assert!(!dirty(&app));
    add(&mut app, "Check R4");
    assert!(app.ui_state.todo.draft.is_empty(), "the field empties");
    assert!(dirty(&app), "an edit marks the project dirty");
    let id = first_id(&app);
    send(&mut app, TodoMsg::EditStarted(id));
    send(&mut app, TodoMsg::EditChanged("Check R4 and R5".into()));
    send(&mut app, TodoMsg::EditSubmitted);
    assert!(app.ui_state.todo.editing.is_none(), "the box closes");
    send(&mut app, TodoMsg::DoneToggled { id, done: true });
    send(&mut app, TodoMsg::Deleted(id));
    assert!(stored(&app).is_empty());

    let steps = [
        vec![("Check R4 and R5".to_string(), true)],
        vec![("Check R4 and R5".to_string(), false)],
        vec![("Check R4".to_string(), false)],
        vec![],
    ];
    for want in steps {
        undo(&mut app);
        assert_eq!(stored(&app), want, "one undo, one edit back");
    }
    assert!(!dirty(&app), "back at the file's content");
}

#[test]
fn an_empty_task_is_refused_and_the_field_keeps_what_was_typed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "   ");
    assert!(stored(&app).is_empty());
    assert_eq!(app.ui_state.todo.draft, "   ");
    assert!(!dirty(&app));
}

#[test]
fn esc_puts_an_edited_text_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "Keep me");
    let id = first_id(&app);
    send(&mut app, TodoMsg::EditStarted(id));
    send(&mut app, TodoMsg::EditChanged("Changed".into()));
    let _ = app.update(Message::Input(crate::app::InputMsg::EscapePressed {
        window: None,
    }));
    assert!(app.ui_state.todo.editing.is_none());
    assert_eq!(stored(&app), vec![("Keep me".to_string(), false)]);
}

/// #3575 item 14: an undo that removes the task being edited closes its
/// box, so the next Esc goes to the canvas and a task added under the
/// same id opens with no old text.
#[test]
fn an_undo_that_removes_the_edited_task_closes_its_box() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "Gone soon");
    let id = first_id(&app);
    send(&mut app, TodoMsg::EditStarted(id));
    send(&mut app, TodoMsg::EditChanged("typed".into()));
    undo(&mut app);
    assert!(stored(&app).is_empty(), "the add is undone");
    assert!(app.ui_state.todo.editing.is_none(), "the box closes");

    add(&mut app, "Next");
    assert_eq!(first_id(&app), id, "the id is used again");
    assert!(app.ui_state.todo.editing.is_none(), "no old text opens");
    let _ = app.finish_update();
    let view = &app.document_view.panel_ctx.todo;
    assert_eq!(view.open[0].editing, None, "the row shows no box");
}

/// An undo that leaves the edited task keeps its box and what was typed.
#[test]
fn an_undo_that_keeps_the_edited_task_keeps_its_box() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "Stays");
    let id = first_id(&app);
    add(&mut app, "Undone");
    send(&mut app, TodoMsg::EditStarted(id));
    send(&mut app, TodoMsg::EditChanged("typed".into()));
    undo(&mut app);
    assert_eq!(stored(&app), vec![("Stays".to_string(), false)]);
    let edit = app.ui_state.todo.editing.as_ref().expect("the box stays");
    assert_eq!((edit.id, edit.text.as_str()), (id, "typed"));
}

#[test]
fn tasks_survive_a_save_and_a_read_of_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "One");
    add(&mut app, "Two");
    let id = first_id(&app);
    send(&mut app, TodoMsg::DoneToggled { id, done: true });
    let project = app.document_state.projects[0].id;
    crate::test_adapter::saves_to_disk(&mut app);
    let task = app.begin_project_save(project).expect("the save starts");
    crate::app::path_ops::settle_task(&mut app, task);
    assert!(!dirty(&app), "saved");
    let path = app.document_state.projects[0].path.clone();
    let read = parse_project(&path).expect("the saved project reads");
    assert_eq!(
        read.project_tasks().unwrap(),
        app.document_state.projects[0].data.project_tasks().unwrap()
    );
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["format"], SNXPRJ_FORMAT_TASKS);
}

/// A sheet of the project with one net label, shown in the main window with
/// that label selected.
pub(super) fn with_selected_label(app: &mut Signex, dir: &std::path::Path) -> (PathBuf, Uuid) {
    let path = dir.join(SHEET);
    let label = Uuid::from_u128(77);
    let sheet = SchematicSheet {
        labels: vec![Label::with_id(
            label,
            "VIN",
            Point::new(10.0, 10.0),
            LabelType::Net,
        )],
        ..Default::default()
    };
    open_with(&mut app.document_state, &path, sheet);
    app.document_state.tabs.push(TabInfo {
        title: SHEET.into(),
        path: path.clone(),
        project_id: Some(app.document_state.projects[0].id),
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path.clone());
    app.interaction_state.canvas.selected = vec![SelectedItem::new(label, SelectedKind::Label)];
    (path, label)
}

#[test]
fn a_task_links_to_the_selection_and_shows_when_its_object_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    let (path, label) = with_selected_label(&mut app, tmp.path());
    send(&mut app, TodoMsg::DraftChanged("Rename VIN".into()));
    send(&mut app, TodoMsg::AddLinkedPressed);
    let task = &app.document_state.projects[0].data.project_tasks().unwrap()[0];
    let target = task.target.clone().expect("linked");
    assert_eq!(target.document, SHEET);
    assert_eq!(target.object, label);
    assert_eq!(target.label.as_deref(), Some("VIN"));

    let view = std::sync::Arc::clone(&app.document_view.panel_ctx.todo);
    assert_eq!(view.status, TodoStatus::Ready);
    let link = view.open[0].link.clone().expect("a link");
    assert_eq!(link.document, "a_root");
    assert!(!link.is_gone, "the label is on its sheet");

    // The label is deleted: the sheet no longer holds it.
    open_with(&mut app.document_state, &path, SchematicSheet::default());
    let _ = app.finish_update();
    let view = &app.document_view.panel_ctx.todo;
    assert!(view.open[0].link.as_ref().is_some_and(|l| l.is_gone));
    assert_eq!(view.open[0].text, "Rename VIN", "the task stays");
}

#[test]
fn a_link_to_a_file_the_project_no_longer_names_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    let project = app.document_state.projects[0].id;
    for (n, document) in [(1, SHEET), (2, "removed.snxsch")] {
        let command = signex_engine::ProjectTaskCommand::Add {
            text: format!("Task {n}"),
            target: Some(signex_types::project::TaskTarget {
                document: document.into(),
                object: Uuid::from_u128(9),
                label: None,
                unknown: Default::default(),
            }),
        };
        assert_eq!(app.apply_project_task(project, &command), Ok(true));
    }
    let _ = app.finish_update();
    let view = &app.document_view.panel_ctx.todo;
    let gone: Vec<bool> = view
        .open
        .iter()
        .map(|row| row.link.as_ref().is_some_and(|l| l.is_gone))
        .collect();
    assert_eq!(
        gone,
        [false, true],
        "a listed sheet not open is taken at its word"
    );
}

#[test]
fn a_link_outside_the_project_opens_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("project");
    std::fs::create_dir(&dir).unwrap();
    let outside = tmp.path().join("outside.snxsch");
    std::fs::write(&outside, b"").unwrap();
    let mut app = app(&dir);
    let project = app.document_state.projects[0].id;
    let documents = [
        outside.to_string_lossy().into_owned(),
        "../outside.snxsch".to_string(),
    ];
    for document in &documents {
        let command = signex_engine::ProjectTaskCommand::Add {
            text: "Look outside".into(),
            target: Some(signex_types::project::TaskTarget {
                document: document.clone(),
                object: Uuid::from_u128(9),
                label: None,
                unknown: Default::default(),
            }),
        };
        assert_eq!(app.apply_project_task(project, &command), Ok(true));
    }
    let _ = app.finish_update();
    let view = std::sync::Arc::clone(&app.document_view.panel_ctx.todo);
    assert!(
        view.open
            .iter()
            .all(|row| row.link.as_ref().is_some_and(|l| l.is_gone)),
        "a document the project does not name shows as gone"
    );
    let tabs = app.document_state.tabs.len();
    let reads = app.document_state.pending_opens.len();
    let ids: Vec<u64> = app.document_state.projects[0]
        .data
        .project_tasks()
        .unwrap()
        .iter()
        .map(|task| task.id)
        .collect();
    for id in ids {
        send(&mut app, TodoMsg::TargetClicked(id));
        assert_eq!(app.document_state.tabs.len(), tabs, "no tab opens");
        assert!(
            app.ui_state.pending_sheet_opens.is_empty(),
            "no sheet is read"
        );
        assert_eq!(
            app.document_state.pending_opens.len(),
            reads,
            "no read starts"
        );
        assert!(app.ui_state.todo.pending_board.is_none(), "no board waits");
    }
}

#[test]
fn without_a_selection_nothing_is_linked_or_added() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    send(&mut app, TodoMsg::DraftChanged("Linked".into()));
    send(&mut app, TodoMsg::AddLinkedPressed);
    assert!(stored(&app).is_empty());
    assert_eq!(app.ui_state.todo.draft, "Linked", "the text stays");
}
