//! One save in flight per writer class (write-ledger.md, Stage D): while its
//! file is not written yet a project folder rename and a branch switch are
//! refused and quit waits; then the save lands.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_vcs::change::BranchTarget;

use super::save_async_tests::empty_board;
use super::save_port_tests::{Scene, ctrl_s, edit, foo_scene, rename};
use crate::app::handlers::menu::export::settle;
use crate::app::project_git::{SwitchRequest, SwitchSurface};
use crate::app::{Message, Signex};

const DCDC: &str =
    include_str!("../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

const NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n= Power stage\nText\n";

/// Begin a save of one class in the project folder: its file and the save's
/// task, not run yet.
type Begin = fn(&mut Scene, &Path) -> (PathBuf, Task<Message>);

fn a_sheet(s: &mut Scene, _folder: &Path) -> (PathBuf, Task<Message>) {
    edit(&mut s.app, &s.sheet, 1);
    (s.sheet.clone(), ctrl_s(&mut s.app))
}

fn a_board(s: &mut Scene, folder: &Path) -> (PathBuf, Task<Message>) {
    let board = folder.join("a.snxpcb");
    s.app.open_pcb_tab(board.clone(), "a".into(), empty_board());
    s.app.document_state.mark_document_dirty(&board);
    let save = ctrl_s(&mut s.app);
    (board, save)
}

fn the_project_file(s: &mut Scene, _folder: &Path) -> (PathBuf, Task<Message>) {
    let file = s.app.document_state.projects[0].path.clone();
    std::fs::remove_file(&file).expect("saved for the first time");
    s.app.document_state.mark_document_dirty(&file);
    let person = s.app.window_subject();
    let save = s.app.begin_project_save_at(&file, person);
    (file, save.expect("the save begins"))
}

fn a_block_diagram(s: &mut Scene, folder: &Path) -> (PathBuf, Task<Message>) {
    let diagram = folder.join("a.snxblk");
    std::fs::write(&diagram, DCDC).expect("the diagram");
    let open = s.app.open_block_diagram_file(diagram.clone());
    settle(&mut s.app, open);
    let save = s.app.begin_block_diagram_save(&diagram);
    (diagram, save.expect("the save begins"))
}

fn a_notebook(s: &mut Scene, folder: &Path) -> (PathBuf, Task<Message>) {
    let notebook = folder.join("notebook").join("design.snxnbk");
    std::fs::create_dir(folder.join("notebook")).expect("its folder");
    std::fs::write(&notebook, NOTEBOOK).expect("the notebook");
    let project = Some(s.project);
    let open = crate::app::NotebookMsg::OpenRequested { project };
    let open = s.app.update(Message::from(open));
    settle(&mut s.app, open);
    let person = s.app.window_subject();
    let save = s.app.begin_notebook_save_at(&notebook, person);
    (notebook, save.expect("the save begins"))
}

fn an_export_job(s: &mut Scene, folder: &Path) -> (PathBuf, Task<Message>) {
    let job = folder.join("a.snxout");
    let draft = s.app.new_output_job_draft(job.clone(), None);
    settle(&mut s.app, draft);
    let person = s.app.window_subject();
    let save = s.app.begin_output_job_save(&job, person, None);
    (job, save.expect("the save begins"))
}

/// The person asks to switch the project's branch; whether it began.
fn switches(app: &mut Signex, folder: &Path) -> bool {
    let project = app.document_state.projects[0].id;
    let _ = app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::ProjectTab(project),
        root: folder.to_path_buf(),
        target: BranchTarget::Local("other".into()),
    });
    app.document_state.branch_switch.is_some()
}

fn check(class: &str, begin: Begin) {
    let (mut s, folder) = foo_scene();
    let (file, save) = begin(&mut s, &folder);
    assert!(
        s.app.document_state.document_saves.is_any_saving(),
        "{class}: counted as saving"
    );

    let renaming = rename(&mut s.app, &folder.join("Foo.snxprj"), "Bar", true);
    drop(renaming);
    let renames = &s.app.document_state.project_folder_renames;
    assert!(renames.is_empty(), "{class}: no rename began");
    let dialog = s.app.ui_state.rename_dialog.as_ref();
    let said = dialog.and_then(|dialog| dialog.error.clone());
    let said = said.unwrap_or_else(|| panic!("{class}: the rename says why"));
    assert!(said.contains("A save is still running"), "{class}: {said}");
    assert!(!switches(&mut s.app, &folder), "{class}: no switch began");

    let quit = s.app.wait_for_document_saves_then(Task::none());
    let quitting = std::thread::spawn(move || crate::persist::run_task::outputs(quit));
    let barrier = s.app.document_state.document_saves.quit_drain();
    barrier.until_waiting(1);
    assert!(!quitting.is_finished(), "{class}: quit waits");

    settle(&mut s.app, save);
    quitting.join().expect("the quit's wait ends");
    assert!(file.is_file(), "{class}: the save landed");
    assert_eq!(s.writes(), 1, "{class}: through the store");
    assert!(!s.app.document_state.document_saves.is_any_saving());
    assert!(folder.is_dir(), "{class}: the folder stays");
}

#[test]
fn a_save_in_flight_holds_a_folder_rename_a_branch_switch_and_quit() {
    let classes: [(&str, Begin); 6] = [
        ("sheet", a_sheet),
        ("board", a_board),
        ("project file", the_project_file),
        ("block diagram", a_block_diagram),
        ("notebook", a_notebook),
        ("Export Job", an_export_job),
    ];
    for (class, begin) in classes {
        check(class, begin);
    }
}
