//! #3082: a landed branch switch reads a clean held Design Notebook again
//! through `refresh_after_switch`, and leaves one with unsaved text alone.

use std::path::{Path, PathBuf};

use super::SwitchDone;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::notebook_tab::NotebookMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

const NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n= Power stage\nText\n";

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

/// A project in `dir` whose notebook holds [`NOTEBOOK`], its tab open.
fn app_with_notebook(dir: &Path) -> (Signex, ProjectId, PathBuf) {
    let path = dir.join("notebook").join("design.snxnbk");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(&path, NOTEBOOK).expect("the notebook");
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    let open = app.update(Message::from(NotebookMsg::OpenRequested {
        project: Some(id),
    }));
    settle(&mut app, open);
    (app, id, path)
}

fn body(app: &Signex, id: ProjectId) -> String {
    app.ui_state.notebook_tabs[&id]
        .text
        .as_ref()
        .expect("text")
        .body()
}

fn switched(root: &Path) -> SwitchDone {
    SwitchDone {
        root: root.to_path_buf(),
        branch: "other".into(),
        changed: vec![PathBuf::from("notebook").join("design.snxnbk")],
        reopen: Vec::new(),
        // The switch changes no `.snxprj`, so no project is marked behind.
        projects: Vec::new(),
    }
}

#[test]
fn a_switch_reads_a_clean_notebook_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, path) = app_with_notebook(dir.path());
    let root = app.document_state.projects[0].dir().to_path_buf();
    std::fs::write(&path, NOTEBOOK.replace("Power stage", "Charger")).unwrap();
    let refresh = app.refresh_after_switch(&switched(&root));
    settle(&mut app, refresh);
    assert!(body(&app, id).contains("Charger"), "{}", body(&app, id));
}

#[test]
fn a_switch_leaves_an_unsaved_notebook_as_typed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, path) = app_with_notebook(dir.path());
    let root = app.document_state.projects[0].dir().to_path_buf();
    let typed = app.update(Message::from(NotebookMsg::TextActed {
        project_id: id,
        action: iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(
            'x',
        )),
    }));
    settle(&mut app, typed);
    let before = body(&app, id);
    std::fs::write(&path, NOTEBOOK.replace("Power stage", "Charger")).unwrap();
    let refresh = app.refresh_after_switch(&switched(&root));
    settle(&mut app, refresh);
    assert_eq!(body(&app, id), before, "the unsaved text is kept");
}
