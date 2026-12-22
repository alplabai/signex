//! #3551 and #3549 items 8 and 13: an open task edit belongs to the project
//! it was opened in, whatever project is in view when it is stored; the
//! panel or project closing drops it, and Esc leaves a hidden one alone; a
//! link names its sheet or board by path key and opens it by the name the
//! project lists, not by raw text; a refusal is worded by the panel.

use signex_engine::ProjectTaskCommand;
use signex_types::project::TaskTarget;
use uuid::Uuid;

use super::TodoMsg;
use super::tests::{SHEET, add, app, send, with_selected_label};
use crate::app::state::ProjectId;
use crate::app::{CaseFold, Signex};
use crate::dock::PanelSite;
use crate::panels::PanelKind;
use crate::test_scope::TestScope;

fn texts(app: &Signex, project: usize) -> Vec<(u64, String)> {
    app.document_state.projects[project]
        .data
        .project_tasks()
        .unwrap()
        .into_iter()
        .map(|task| (task.id, task.text))
        .collect()
}

/// A second project B in its own folder holding task 1 "B task", next to
/// the app's project A.
fn add_project_b(app: &mut Signex, dir: &std::path::Path) -> ProjectId {
    let folder = dir.join("b");
    std::fs::create_dir(&folder).unwrap();
    let mut project = app.document_state.projects[0].clone();
    project.id = app.document_state.mint_project_id();
    project.path = folder.join("ProjectB.snxprj");
    project.data.name = "ProjectB".into();
    project.data.dir = folder.to_string_lossy().into_owned();
    project.data.restore_tasks_value(None);
    project.data.add_task("B task", None).unwrap();
    let id = project.id;
    app.document_state.projects.push(project);
    id
}

/// Whether a logged line holds `text`; the test installs the logger first.
fn said(text: &str) -> bool {
    crate::diagnostics::recent_entries()
        .iter()
        .any(|entry| entry.message.contains(text))
}

/// #3551: an edit opened in A and stored while B is in view lands in A's
/// task; B's task with the same id is untouched and B stays clean.
#[test]
fn an_edit_is_stored_in_the_project_it_was_opened_in() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "A task");
    let b = add_project_b(&mut app, tmp.path());
    send(&mut app, TodoMsg::EditStarted(1));
    send(&mut app, TodoMsg::EditChanged("A task, edited".into()));

    app.open_project_tab(1);
    let _ = app.finish_update();
    assert_eq!(app.todo_project(), Some(b), "B is in view");
    let view = &app.document_view.panel_ctx.todo;
    assert_eq!(view.open[0].text, "B task");
    assert_eq!(view.open[0].editing, None, "A's edit never shows on B");

    send(&mut app, TodoMsg::EditSubmitted);
    assert_eq!(texts(&app, 0), [(1, "A task, edited".to_string())]);
    assert_eq!(texts(&app, 1), [(1, "B task".to_string())]);
    let b_path = app.document_state.projects[1].path.clone();
    assert!(!app.document_state.is_document_dirty(&b_path), "B is clean");
    assert!(app.ui_state.todo.editing.is_none(), "the box closes");
}

/// #3551: while another project is in view, Esc goes to the canvas and A's
/// edit waits; back on A its box shows the typed text again.
#[test]
fn esc_on_another_project_leaves_the_edit_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "A task");
    add_project_b(&mut app, tmp.path());
    send(&mut app, TodoMsg::EditStarted(1));
    send(&mut app, TodoMsg::EditChanged("typed".into()));
    app.open_project_tab(1);
    let _ = app.finish_update();
    assert!(!app.cancel_todo_edit(), "Esc is not taken");
    assert!(app.ui_state.todo.editing.is_some(), "the edit waits");

    app.open_project_tab(0);
    let _ = app.finish_update();
    let view = &app.document_view.panel_ctx.todo;
    assert_eq!(view.open[0].editing.as_deref(), Some("typed"));
}

/// #3551: closing the panel drops the open edit, so the next Esc on a
/// canvas cancels the tool instead of an edit no box shows.
#[test]
fn closing_the_panel_drops_the_open_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "A task");
    send(&mut app, TodoMsg::EditStarted(1));
    assert!(app.document_view.dock.close_panel(PanelKind::Todo));
    let _ = app.finish_update();
    assert!(app.ui_state.todo.editing.is_none());
    assert!(!app.cancel_todo_edit(), "Esc goes on to the canvas");
}

/// #3551: with the panel docked behind another tab, Esc goes to the canvas
/// and the edit waits; in front again, its box shows the typed text.
#[test]
fn esc_with_the_panel_behind_another_tab_leaves_the_edit_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "A task");
    send(&mut app, TodoMsg::EditStarted(1));
    send(&mut app, TodoMsg::EditChanged("typed".into()));
    let dock = &mut app.document_view.dock;
    let Some(PanelSite::Docked(position, _)) = dock.locate(PanelKind::Todo) else {
        panic!("the panel is docked");
    };
    let other = crate::panels::ALL_PANELS
        .iter()
        .copied()
        .find(|&kind| kind != PanelKind::Todo && dock.locate(kind).is_none())
        .expect("a panel that is not open");
    dock.show_panel_at(position, other);
    let _ = app.finish_update();
    assert!(app.is_panel_open(PanelKind::Todo), "still docked");
    assert!(!app.is_panel_shown(PanelKind::Todo), "behind another tab");

    let _ = app.update(crate::app::Message::Input(
        crate::app::InputMsg::EscapePressed { window: None },
    ));
    assert!(!app.cancel_todo_edit(), "Esc is not taken");
    assert!(app.ui_state.todo.editing.is_some(), "the edit waits");

    app.document_view.dock.show_panel(PanelKind::Todo);
    let _ = app.finish_update();
    let view = &app.document_view.panel_ctx.todo;
    assert_eq!(view.open[0].editing.as_deref(), Some("typed"));
    assert!(app.cancel_todo_edit(), "in front, Esc puts the text back");
}

/// #3551: an edit whose project is no longer loaded is refused with a
/// Messages line and changes no other project.
#[test]
fn an_edit_of_a_closed_project_is_refused() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "A task");
    send(&mut app, TodoMsg::EditStarted(1));
    send(&mut app, TodoMsg::EditChanged("lost".into()));
    let gone = app.document_state.mint_project_id();
    app.ui_state.todo.editing.as_mut().unwrap().project = gone;
    let _ = app.handle_todo_message(TodoMsg::EditSubmitted);
    assert_eq!(texts(&app, 0), [(1, "A task".to_string())]);
    assert!(app.ui_state.todo.editing.is_none());
    assert!(said("its project is no longer open"));

    // Through the update loop the orphan edit is dropped at once.
    send(&mut app, TodoMsg::EditStarted(1));
    app.ui_state.todo.editing.as_mut().unwrap().project = gone;
    let _ = app.finish_update();
    assert!(app.ui_state.todo.editing.is_none());
}

fn link_to(document: &str) -> ProjectTaskCommand {
    ProjectTaskCommand::Add {
        text: format!("Look at {document}"),
        target: Some(TaskTarget {
            document: document.into(),
            object: Uuid::from_u128(9),
            label: None,
            unknown: Default::default(),
        }),
    }
}

/// #3549 item 8: a project listing `./a_root.snxsch` and `./board.snxpcb`,
/// on a volume that ignores case, names the documents its links store.
#[test]
fn a_link_matches_its_document_by_path_key() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    let loaded = &mut app.document_state.projects[0];
    loaded.case_fold = CaseFold::from_probe(true);
    loaded.data.sheets[0].filename = "./a_root.snxsch".into();
    loaded.data.schematic_root = Some("./a_root.snxsch".into());
    loaded.data.pcb_file = Some("./board.snxpcb".into());
    let project = loaded.id;
    for document in ["a_root.snxsch", "A_ROOT.snxsch", "board.snxpcb"] {
        assert_eq!(
            app.apply_project_task(project, &link_to(document)),
            Ok(true)
        );
    }
    let _ = app.finish_update();
    let links: Vec<(bool, bool)> = app
        .document_view
        .panel_ctx
        .todo
        .open
        .iter()
        .map(|row| row.link.as_ref().map(|l| (l.is_gone, l.on_board)).unwrap())
        .collect();
    assert_eq!(links, [(false, false), (false, false), (false, true)]);
}

/// #3549 item 13: a task no longer in the list is worded by the panel, not
/// by the refusal's English text.
#[test]
fn an_unknown_task_is_worded_by_the_panel() {
    // Only this thread's lines: another test's refusal is not this one's.
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "A task");
    send(
        &mut app,
        TodoMsg::DoneToggled {
            id: 424_242,
            done: true,
        },
    );
    assert!(scope.said("it is no longer in the project's To-Do list"));
    assert!(!scope.said("has no task 424242"));
}

/// Proof for the check above: a refusal's line, the one that would carry
/// the English text, is logged on the test's own thread (`update`), so the
/// scope sees it. The English text itself has no path into Messages.
#[test]
fn a_refused_task_edit_is_seen_by_the_scope_plant() {
    let scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    add(&mut app, "A task");
    let worded = "it is no longer in the project's To-Do list";
    let before = scope.count(worded);
    send(
        &mut app,
        TodoMsg::DoneToggled {
            id: 434_343,
            done: true,
        },
    );
    assert_eq!(scope.count(worded), before + 1, "{:?}", scope.lines());
}

fn link_to_object(document: &str, object: Uuid) -> ProjectTaskCommand {
    ProjectTaskCommand::Add {
        text: format!("Look at {document}"),
        target: Some(TaskTarget {
            document: document.into(),
            object,
            label: None,
            unknown: Default::default(),
        }),
    }
}

fn task_ids(app: &Signex) -> Vec<u64> {
    let tasks = app.document_state.projects[0].data.project_tasks().unwrap();
    tasks.iter().map(|task| task.id).collect()
}

/// #3549 item 8: a case variant of a listed sheet, on a volume that ignores
/// case, is checked against the open sheet under its listed name, and its
/// link goes to that tab, not a second one.
#[test]
fn a_case_variant_link_reaches_the_listed_sheets_tab() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    app.document_state.projects[0].case_fold = CaseFold::from_probe(true);
    let (path, label) = with_selected_label(&mut app, tmp.path());
    let project = app.document_state.projects[0].id;
    for object in [label, Uuid::from_u128(5)] {
        let command = link_to_object("A_ROOT.snxsch", object);
        assert_eq!(app.apply_project_task(project, &command), Ok(true));
    }
    let _ = app.finish_update();
    let gone: Vec<bool> = app
        .document_view
        .panel_ctx
        .todo
        .open
        .iter()
        .map(|row| row.link.as_ref().unwrap().is_gone)
        .collect();
    assert_eq!(gone, [false, true], "checked against the open sheet");

    app.open_project_tab(0);
    let _ = app.finish_update();
    let tabs = app.document_state.tabs.len();
    let id = task_ids(&app)[0];
    send(&mut app, TodoMsg::TargetClicked(id));
    assert_eq!(app.document_state.tabs.len(), tabs, "no second tab");
    assert!(app.ui_state.pending_sheet_opens.is_empty(), "no read");
    assert_eq!(app.active_tab_path().as_deref(), Some(path.as_path()));
}

/// #3549 item 8: an `x/../name` link opens the path the project lists, so
/// `x` (a symlink, say) is never followed.
#[test]
fn a_dot_dot_link_opens_the_listed_path() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(tmp.path());
    let project = app.document_state.projects[0].id;
    let command = link_to_object(&format!("x/../{SHEET}"), Uuid::from_u128(9));
    assert_eq!(app.apply_project_task(project, &command), Ok(true));
    let id = task_ids(&app)[0];
    send(&mut app, TodoMsg::TargetClicked(id));
    let opened: Vec<_> = app.ui_state.pending_sheet_opens.keys().cloned().collect();
    assert_eq!(opened, [tmp.path().join(SHEET)]);
}
