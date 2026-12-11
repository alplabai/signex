//! #3743: font file work that outlives its project's state. An add whose
//! project closes during the copy is answered and its copy removed; a branch
//! switch does not start while a font file is being copied or removed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::project::write_project;

use super::{ProjectFontsMsg, store};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;

const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

fn open(mut app: Signex) -> (Signex, ProjectId) {
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    (app, id)
}

fn app() -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let (app, id) = open(app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]));
    (app, id, dir)
}

fn font_file(outside: &Path) -> PathBuf {
    let path = outside.join("House.ttf");
    std::fs::write(&path, ROBOTO).expect("a font file");
    path
}

fn copies(project_dir: &Path) -> Vec<PathBuf> {
    match std::fs::read_dir(project_dir.join("assets").join("fonts")) {
        Ok(entries) => entries.map(|entry| entry.expect("entry").path()).collect(),
        Err(_) => Vec::new(),
    }
}

fn fonts_message(project_id: ProjectId, msg: ProjectFontsMsg) -> Message {
    Message::Project(ProjectMsg::Tab(ProjectTabMsg::Fonts { project_id, msg }))
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

#[test]
fn an_add_whose_project_closes_during_the_copy_is_answered_and_leaves_no_file() {
    let (mut app, _id, dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let font = font_file(outside.path());
    let operands = [
        format!("document={}", app.document_state.projects[0].path.display()),
        format!("path={}", font.display()),
    ];
    let command = AppCommandId::new("project_add_font").expect("a catalog id");
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, task) = super::project_add_font(&mut app, &args);
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("the add did not wait for its copy: {outcome:?}");
    };

    app.document_state.projects.clear();
    settle(&mut app, task);

    let answered = app.document_state.agent_edits.finished.get(&ticket);
    assert!(
        matches!(answered, Some(CommandOutcome::Disabled { .. })),
        "the add is answered Disabled: {answered:?}"
    );
    assert!(copies(dir.path()).is_empty(), "the copy is removed");
}

#[test]
fn a_font_copy_in_flight_counts_as_a_write_for_a_branch_switch() {
    let (mut app, id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let picked = ProjectFontsMsg::FilePicked(Some(font_file(outside.path())));
    assert!(!app.a_write_is_running());

    let task = app.update(fonts_message(id, picked));
    assert!(app.a_write_is_running(), "the copy is a running write");

    settle(&mut app, task);
    assert!(!app.a_write_is_running(), "the copy finished");
}

#[test]
fn a_font_removal_in_flight_counts_as_a_write_for_a_branch_switch() {
    use crate::app::document_lease::tests::{hold, holder_host};
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let workspace = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let (mut app, id) = open(workspace.with_extensions(host));
    let outside = tempfile::tempdir().expect("a folder");
    let font = font_file(outside.path());
    let project_dir = app.document_state.projects[0].dir().to_path_buf();
    let stored = store::store_font_file(&font, &project_dir, &HashSet::new());
    // Held since the copy began: the file is not listed, so it is removed.
    let project_file = app.document_state.projects[0].path.clone();
    hold(&book, &project_file);

    let landed = ProjectFontsMsg::FileStored {
        source: font,
        stored: Arc::new(stored),
        waiting: None,
    };
    let task = app.update(fonts_message(id, landed));
    assert!(app.a_write_is_running(), "the removal is a running write");

    settle(&mut app, task);
    assert!(!app.a_write_is_running(), "the removal finished");
    assert!(copies(&project_dir).is_empty(), "the copy is removed");
}
