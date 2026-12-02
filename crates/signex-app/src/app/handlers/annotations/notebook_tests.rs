//! #3187, mockup row 165: the Annotations panel and the notebook tab,
//! driven through `Signex::update`. New annotation is live only while the
//! notebook tab shows the notebook file and writes one Note block there
//! (one edit, the file unsaved, nothing on disk); the empty card's buttons
//! open the tab's create and import paths; Open in notebook moves the tab
//! to a block of the notebook file and does nothing for a chapter's block
//! (decision 2026-11-27). #3186: the panel context names the notebook tab
//! or the block diagram tab in front.

use std::path::{Path, PathBuf};

use iced::widget::text_editor::{Action, Edit};
use signex_notebook::Template;

use crate::app::block_diagram::BlockDiagramMsg;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, NotebookMsg, ProjectId, Signex, TabKind};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::dock::DockMessage;
use crate::io_ports::{HeadlessAnswers, IoPorts};
use crate::panels::annotations::{AnnotationRow, ListStatus, NotebookReach, RowKey};
use crate::panels::{AnnotationsMsg, FrontTab, PanelMsg};
use crate::tab_bar::TabMessage;
use crate::task_driver::TaskDriver;

/// A notebook file with a header, a section and one Decision block on
/// file line 6.
const NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Power stage\n\
    #annotation(kind: \"decision\", status: \"accepted\", title: \"Use the LDO\")[Chosen.]\n\
    The divider sets the rail.\n";

/// A chapter file the notebook tab does not show.
const CHAPTER: &str = "#annotation(kind: \"note\", title: \"Bring-up\")[First power-on.]\n";

fn notebook_file(dir: &Path) -> PathBuf {
    dir.join("notebook").join("design.snxnbk")
}

fn chapter_file(dir: &Path) -> PathBuf {
    dir.join("notebook").join("chapters").join("bringup.snxnbk")
}

/// A project in `dir`, no sheet open, dialogs answered from the returned
/// answers.
fn app_in(dir: &Path) -> (Signex, ProjectId, HeadlessAnswers) {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let answers = HeadlessAnswers::default();
    app.ui_state.io = IoPorts::headless(answers.clone());
    let id = app.document_state.projects[0].id;
    (app, id, answers)
}

/// The project with its notebook file and a chapter written.
fn app_with_notebook(dir: &Path) -> (Signex, ProjectId) {
    std::fs::create_dir_all(chapter_file(dir).parent().expect("a folder")).expect("folders");
    std::fs::write(notebook_file(dir), NOTEBOOK).expect("the notebook");
    std::fs::write(chapter_file(dir), CHAPTER).expect("the chapter");
    let (app, id, _answers) = app_in(dir);
    (app, id)
}

fn settle(app: &mut Signex, message: Message) {
    let task = app.update(message);
    TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

fn panel(app: &mut Signex, msg: AnnotationsMsg) {
    settle(
        app,
        Message::Dock(DockMessage::Panel(PanelMsg::Annotations(msg))),
    );
}

fn open_tab(app: &mut Signex, id: ProjectId) {
    settle(
        app,
        Message::from(NotebookMsg::OpenRequested { project: Some(id) }),
    );
}

fn reach(app: &Signex) -> NotebookReach {
    app.document_view.panel_ctx.annotations.notebook
}

fn body(app: &Signex, id: ProjectId) -> String {
    app.ui_state.notebook_tabs[&id]
        .text
        .as_ref()
        .expect("the tab holds text")
        .body()
}

fn generation(app: &Signex, id: ProjectId) -> u64 {
    app.ui_state.notebook_tabs[&id]
        .text
        .as_ref()
        .expect("the tab holds text")
        .generation
}

fn is_dirty(app: &Signex, id: ProjectId) -> bool {
    let path = app.document_state.notebooks[&id].path.clone();
    app.document_state.is_document_dirty(&path)
}

fn cursor_line(app: &Signex, id: ProjectId) -> usize {
    app.ui_state.notebook_tabs[&id]
        .text
        .as_ref()
        .expect("the tab holds text")
        .cursor()
        .0
}

/// The listed row titled `title`.
fn row<'a>(app: &'a Signex, title: &str) -> &'a AnnotationRow {
    app.document_view
        .panel_ctx
        .annotations
        .groups
        .iter()
        .flat_map(|group| &group.rows)
        .find(|row| row.title == title)
        .unwrap_or_else(|| panic!("no row {title}"))
}

fn front_is_notebook(app: &Signex, id: ProjectId) -> bool {
    let docs = &app.document_state;
    matches!(docs.tabs[docs.active_tab].kind, TabKind::Notebook(held) if held == id)
}

#[test]
fn new_annotation_is_live_only_while_the_notebook_tab_shows_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path());
    assert_eq!(reach(&app), NotebookReach::NotOpen, "no tab yet");
    open_tab(&mut app, id);
    assert_eq!(reach(&app), NotebookReach::Editable);
    let idx = app.notebook_tab_index(id).expect("the tab");
    let _ = app.close_notebook_tab(idx, false);
    let _ = app.sync_annotations_panel();
    assert_eq!(reach(&app), NotebookReach::NotOpen, "the tab closed");
}

#[test]
fn new_annotation_writes_one_note_at_the_cursor_unsaved_and_nothing_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path());
    open_tab(&mut app, id);
    let before = body(&app, id);
    let edits = generation(&app, id);
    assert!(!is_dirty(&app, id));
    panel(&mut app, AnnotationsMsg::NewAnnotationPressed);
    let after = body(&app, id);
    assert_eq!(after.matches("#note(").count(), 1, "{after}");
    assert_eq!(before.matches("#note(").count(), 0);
    assert_eq!(generation(&app, id), edits + 1, "one edit");
    assert!(is_dirty(&app, id), "the file is unsaved");
    let on_disk = std::fs::read_to_string(notebook_file(dir.path())).expect("the file");
    assert_eq!(on_disk, NOTEBOOK, "nothing written before Save");
    assert!(front_is_notebook(&app, id), "the tab is in front");
    // One undo step: a single Undo in the tab takes the whole Note back and
    // the file reads as saved again.
    settle(
        &mut app,
        Message::from(NotebookMsg::TextActed {
            project_id: id,
            action: Action::Edit(Edit::Undo),
        }),
    );
    assert_eq!(body(&app, id), before, "one Undo takes the Note back");
    assert!(!is_dirty(&app, id), "back to the file");
}

#[test]
fn new_annotation_without_the_tab_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path());
    panel(&mut app, AnnotationsMsg::RefreshRequested);
    panel(&mut app, AnnotationsMsg::NewAnnotationPressed);
    assert!(app.notebook_tab_index(id).is_none(), "no tab opened");
    assert!(!app.document_state.notebooks.contains_key(&id));
    let on_disk = std::fs::read_to_string(notebook_file(dir.path())).expect("the file");
    assert_eq!(on_disk, NOTEBOOK);
}

#[test]
fn new_notebook_opens_the_tab_on_its_templates_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, _answers) = app_in(dir.path());
    panel(&mut app, AnnotationsMsg::RefreshRequested);
    assert_eq!(
        app.document_view.panel_ctx.annotations.status,
        ListStatus::NoNotebook
    );
    panel(&mut app, AnnotationsMsg::NewNotebookPressed);
    assert!(front_is_notebook(&app, id));
    assert_eq!(
        app.document_state.notebooks[&id].load,
        signex_notebook::NotebookLoad::Missing,
        "the empty state, with its templates"
    );
    assert!(!dir.path().join("notebook").exists(), "nothing written");
}

#[test]
fn import_opens_the_tab_and_its_picker_and_the_files_start_an_unsaved_notebook() {
    let dir = tempfile::tempdir().unwrap();
    let typ = dir.path().join("lab.typ");
    std::fs::write(&typ, "= Lab notes\nFirst entry.\n").expect("the .typ file");
    let (mut app, id, answers) = app_in(dir.path());
    panel(&mut app, AnnotationsMsg::RefreshRequested);
    // The picker's answer: the `paths` argument of a headless run.
    answers.set("paths", typ.to_string_lossy());
    panel(&mut app, AnnotationsMsg::ImportPressed);
    assert!(front_is_notebook(&app, id));
    assert!(body(&app, id).contains("= Lab notes"), "{}", body(&app, id));
    assert!(is_dirty(&app, id), "unsaved");
    assert!(
        !notebook_file(dir.path()).exists(),
        "nothing written before Save"
    );
}

#[test]
fn open_in_notebook_moves_the_tab_to_the_blocks_line() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path());
    open_tab(&mut app, id);
    let decision = row(&app, "Use the LDO").clone();
    assert!(decision.in_notebook_file);
    assert_eq!(decision.line, 6);
    assert_eq!(cursor_line(&app, id), 0);
    panel(
        &mut app,
        AnnotationsMsg::OpenInNotebookPressed(decision.key),
    );
    // File line 6 is body line 2, counted from 0 past the three header lines.
    assert_eq!(cursor_line(&app, id), 2);
    assert!(front_is_notebook(&app, id));
}

#[test]
fn a_chapters_block_is_not_opened_in_the_notebook_tab() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path());
    open_tab(&mut app, id);
    let bringup = row(&app, "Bring-up").clone();
    assert!(!bringup.in_notebook_file, "a chapter file");
    let key = RowKey {
        file: chapter_file(dir.path()),
        line: bringup.line,
    };
    assert_eq!(bringup.key, key);
    panel(&mut app, AnnotationsMsg::OpenInNotebookPressed(key));
    assert_eq!(cursor_line(&app, id), 0, "the cursor stays");
}

/// #3186: the panel context names the notebook tab in front, so the
/// Properties dock shows its line.
#[test]
fn the_panel_context_names_the_notebook_tab_in_front() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path());
    assert_eq!(app.document_view.panel_ctx.front_tab, FrontTab::Other);
    open_tab(&mut app, id);
    assert_eq!(app.document_view.panel_ctx.front_tab, FrontTab::Notebook);
}

/// #3186: the block diagram tab in front, reached through the update loop
/// (File ▸ New ▸ Block Diagram, then the tab bar), and another tab after it.
#[test]
fn the_panel_context_names_the_block_diagram_tab_in_front() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id, _answers) = app_in(dir.path());
    app.document_state.active_project = Some(id);
    let _ = app.update(Message::from(BlockDiagramMsg::NewRequested));
    assert_eq!(
        app.document_view.panel_ctx.front_tab,
        FrontTab::BlockDiagram
    );
    let diagram = app.document_state.active_tab;
    app.open_project_tab(0);
    let project = app.document_state.active_tab;
    assert_ne!(diagram, project, "the Project tab is its own tab");
    let window = app.ui_state.main_window_id.expect("the main window");
    let select = |index| Message::Tab {
        window_id: window,
        msg: TabMessage::Select(index),
    };
    let _ = app.update(select(diagram));
    assert_eq!(
        app.document_view.panel_ctx.front_tab,
        FrontTab::BlockDiagram,
        "back on the block diagram"
    );
    let _ = app.update(select(project));
    assert_eq!(
        app.document_view.panel_ctx.front_tab,
        FrontTab::Other,
        "the Project tab keeps its own line"
    );
}

/// Import .typ… while the notebook tab already holds a notebook from a
/// template (not saved, so the panel still shows its empty card) runs no
/// import and says why in the Messages panel.
#[test]
fn import_over_an_unsaved_template_runs_nothing_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let typ = dir.path().join("lab.typ");
    std::fs::write(&typ, "= Lab notes\nFirst entry.\n").expect("the .typ file");
    let (mut app, id, answers) = app_in(dir.path());
    panel(&mut app, AnnotationsMsg::RefreshRequested);
    panel(&mut app, AnnotationsMsg::NewNotebookPressed);
    settle(
        &mut app,
        Message::from(NotebookMsg::TemplatePicked {
            project_id: id,
            template: Template::DesignReport,
        }),
    );
    let before = body(&app, id);
    assert_eq!(
        app.document_view.panel_ctx.annotations.status,
        ListStatus::NoNotebook,
        "nothing on disk yet, so the card stays"
    );
    // Were the picker to open, it would import this file.
    answers.set("paths", typ.to_string_lossy());
    let mark = newest_entry_id();
    panel(&mut app, AnnotationsMsg::ImportPressed);
    assert_eq!(body(&app, id), before, "the template is kept as it is");
    assert!(!before.contains("= Lab notes"));
    let file = notebook_file(dir.path()).display().to_string();
    let said: Vec<String> = entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|line| line.contains(&file) && line.contains("Import .typ"))
        .collect();
    assert_eq!(said.len(), 1, "one Messages line: {said:?}");
    assert!(said[0].contains("already holds a notebook"), "{}", said[0]);
    assert!(!notebook_file(dir.path()).exists(), "nothing written");
}

mod import;
