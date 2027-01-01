//! #3053 — History restores a block diagram: the file is rewritten from the
//! revision, the open diagram becomes what it holds, and a restore over
//! unsaved edits asks first, as it does for a sheet.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::RenderTranslatable as _;

use super::restore_commit_tests::{commit_revision, restore};
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Signex, TabKind};
use crate::keymap::AppCommandId;
use crate::persist::run_task::outputs;
use crate::task_driver::TaskDriver;

const DCDC: &str =
    include_str!("../../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

/// The same diagram with its first block renamed: a later revision.
fn renamed() -> String {
    DCDC.replacen("name = \"Power In\"", "name = \"Power Input\"", 1)
}

fn has_block(app: &Signex, path: &Path, name: &str) -> bool {
    let editor = &app.document_state.block_diagrams.editors[path];
    editor.diagram.blocks.iter().any(|block| block.name == name)
}

/// The project at `dir` with git on, and the diagram at `path` open in its tab.
fn app_showing(dir: &Path, path: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let task = app.open_block_diagram_file(path.to_path_buf());
    TaskDriver::new().settle(&mut app, task).expect("settles");
    let tab = (app.document_state.tabs.iter())
        .position(|tab| matches!(&tab.kind, TabKind::BlockDiagram(p) if p == path))
        .expect("the diagram has a tab");
    app.document_state.active_tab = tab;
    crate::test_adapter::saves_to_disk(&mut app);
    app
}

/// Two revisions of `name.snxblk`: the sha of the first and the second's path.
fn two_revisions(dir: &Path, first: &str, second: &str) -> (String, PathBuf) {
    let path = dir.join("dcdc.snxblk");
    let sha = commit_revision(dir, &path, first);
    commit_revision(dir, &path, second);
    (sha, path)
}

#[test]
fn history_offers_the_diagram_file_and_restores_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (sha, path) = two_revisions(dir.path(), DCDC, &renamed());
    let mut app = app_showing(dir.path(), &path);
    assert!(has_block(&app, &path, "Power Input"));
    assert_eq!(app.history_target_path(), Some(path.clone()));

    restore(&mut app, &sha);

    assert_eq!(std::fs::read_to_string(&path).expect("read"), DCDC);
    assert!(has_block(&app, &path, "Power In"), "the diagram follows");
    let editor = &app.document_state.block_diagrams.editors[&path];
    assert!(!editor.is_dirty(), "it matches the restored file");
    assert!(editor.undo.is_empty(), "a new history");
    assert!(!app.document_state.is_document_dirty(&path));
    let pending = &app.document_state.version_queue.queued();
    assert_eq!(pending.len(), 1, "exactly one commit queued");
    assert!(pending[0].message.starts_with("Restore "));
}

#[test]
fn restoring_over_unsaved_edits_asks_first_and_then_replaces_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (sha, path) = two_revisions(dir.path(), DCDC, &renamed());
    let mut app = app_showing(dir.path(), &path);
    let editor = app
        .document_state
        .block_diagrams
        .editors
        .get_mut(&path)
        .expect("open");
    editor.record(editor.diagram.clone(), 10);
    editor.diagram.blocks.clear();
    app.document_state.sync_block_diagram_dirty(&path);
    assert!(app.document_state.is_document_dirty(&path));

    let _ = app.click_restore_on_listed_history(&sha);
    assert_eq!(
        app.document_view.history.pending_restore.as_deref(),
        Some(sha.as_str()),
        "the first click arms the confirmation"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        renamed(),
        "nothing was written"
    );
    assert!(
        app.document_state.block_diagrams.editors[&path]
            .diagram
            .blocks
            .is_empty()
    );

    restore(&mut app, &sha);

    assert_eq!(std::fs::read_to_string(&path).expect("read"), DCDC);
    assert!(has_block(&app, &path, "Power In"));
    assert!(!app.document_state.block_diagrams.editors[&path].is_dirty());
}

/// A regenerate lands while History restores its diagram: its write waits for
/// the restore and is answered when that ends, here refused over the restored
/// version (#4509).
#[test]
fn a_write_that_waited_for_a_restore_is_answered_when_it_ends() {
    let regenerate = ("regenerate_block_diagram", "apply=true");
    write_behind_a_restore(regenerate, false, "was not written");
}

/// The same for an overwrite: the restored file is not the one it was given
/// for (#4508).
#[test]
fn an_overwrite_that_waited_for_a_restore_leaves_the_restored_file() {
    let overwrite = ("generate_block_diagram", "overwrite=true");
    write_behind_a_restore(overwrite, false, "after the run started");
}

/// The diagram opened again while the write waits for the restore: the open
/// tab is what the refusal names (#4508).
#[test]
fn a_write_that_waited_for_a_restore_never_writes_under_a_diagram_opened_meanwhile() {
    for run in [
        ("regenerate_block_diagram", "apply=true"),
        ("generate_block_diagram", "overwrite=true"),
    ] {
        write_behind_a_restore(run, true, "open in a tab");
    }
}

/// Run the command `id` up to its landing behind a restore of its diagram,
/// opened again meanwhile with `reopens`: refused once with `expected`, the
/// restored file kept.
fn write_behind_a_restore((id, operand): (&str, &str), reopens: bool, expected: &str) {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hierarchy(dir.path(), &[("Alpha", "a.snxsch")]);
    let (sha, path) = two_revisions(dir.path(), DCDC, &renamed());
    let mut app = app_on(dir.path());
    app.document_state.projects[0].data.enable_git = true;

    let command = AppCommandId::new(id).expect("catalog id");
    let project = format!("document={}", dir.path().join("ProjectA.snxprj").display());
    let target = format!("path={}", path.display());
    let operands = [project.as_str(), target.as_str(), operand];
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, run) = app.run_operands(&command, &args);
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("{outcome:?}");
    };
    let derived = outputs(run);

    let opened = app.open_block_diagram_file(path.clone());
    TaskDriver::new().settle(&mut app, opened).expect("settles");
    let restoring = app.click_restore_on_listed_history(&sha);
    // The run never writes under an open tab; the restore goes on without it.
    let tab = app.block_diagram_tab(&path).expect("its tab");
    let closed = app.close_tab_now(tab);
    let landed: Vec<Task<_>> = (derived.into_iter())
        .map(|message| app.update(message))
        .collect();
    assert_eq!(app.ui_state.waiting_file_writes.len(), 1, "it waits");
    if reopens {
        let opened = app.open_block_diagram_file(path.clone());
        TaskDriver::new().settle(&mut app, opened).expect("settles");
        assert!(app.block_diagram_tab(&path).is_some(), "the tab is open");
    }

    let rest = Task::batch(landed.into_iter().chain([restoring, closed]));
    let (outcome, _) = app.settle_deferred(ticket, rest);
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("{outcome:?}");
    };
    let why = reason.render_en_us();
    assert!(why.contains(expected), "{id}: {why}");
    assert!(app.take_finished_edit(ticket).is_none(), "answered once");
    assert!(app.ui_state.waiting_file_writes.is_empty());
    let held = &app.document_state.project_writes;
    assert!(held.is_empty(), "a folder rename may run again");
    assert_eq!(std::fs::read_to_string(&path).expect("read"), DCDC);
}
