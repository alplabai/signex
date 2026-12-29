//! Rename Project that moves only the `.snxprj` (the folder keeps its name)
//! runs the move on a worker (#859): nothing moves in `update`, the paths are
//! held until it reports, and a failure or a closed project is reported.

use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};

use super::project_rename_tests::{Fixture, fixture, run_task, submit_rename};
use crate::app::Message;
use crate::autosave::{AutosaveMsg, sidecar};
use crate::persist::run_task::outputs;

/// A project whose folder is not named after it, so only the file moves.
fn file_only(root: &Path) -> (Fixture, PathBuf) {
    let mut fx = fixture(root, "Foo", false);
    let renamed = root.join("work");
    std::fs::rename(&fx.folder, &renamed).expect("move folder");
    let old_file = renamed.join("Foo.snxprj");
    let project = &mut fx.app.document_state.projects[0];
    project.path = old_file.clone();
    project.data.dir = renamed.to_string_lossy().into_owned();
    crate::test_adapter::saves_to_disk(&mut fx.app);
    (fx, old_file)
}

#[cfg(unix)]
fn dialog_error(fx: &Fixture) -> String {
    let dialog = fx.app.ui_state.rename_dialog.as_ref();
    dialog.and_then(|d| d.error.clone()).unwrap_or_default()
}

/// A name held by a link that leads nowhere is taken: the link is kept.
#[cfg(unix)]
#[test]
fn a_name_held_by_a_dangling_link_is_not_replaced() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let taken = old_file.with_file_name("Bar.snxprj");
    std::os::unix::fs::symlink(root.path().join("nowhere"), &taken).expect("linked");

    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    run_task(&mut fx.app, task);

    let kind = std::fs::symlink_metadata(&taken).expect("the link");
    assert!(kind.file_type().is_symlink(), "the link was replaced");
    assert!(old_file.exists(), "the project did not move");
    assert!(dialog_error(&fx).contains("already exists"));
}

/// As a sheet: a project file that is a link keeps its name, and its link.
#[cfg(unix)]
#[test]
fn a_project_file_that_is_a_link_is_not_renamed() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let real = old_file.with_file_name("shared.dat");
    std::fs::rename(&old_file, &real).expect("moved");
    std::os::unix::fs::symlink(&real, &old_file).expect("linked");

    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    run_task(&mut fx.app, task);

    let kind = std::fs::symlink_metadata(&old_file).expect("the link");
    assert!(kind.file_type().is_symlink());
    assert!(!old_file.with_file_name("Bar.snxprj").exists());
    assert!(dialog_error(&fx).contains("is a link to another file"));
    assert_eq!(fx.app.document_state.projects[0].path, old_file);
}

fn completion(task: iced::Task<Message>) -> Message {
    let mut messages = outputs(task);
    assert_eq!(messages.len(), 1, "one completion per worker");
    messages.remove(0)
}

#[test]
fn the_file_moves_when_the_worker_runs_not_in_update() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let new_file = old_file.with_file_name("Bar.snxprj");

    let task = submit_rename(&mut fx.app, &old_file, "Bar");

    assert!(old_file.exists() && !new_file.exists(), "update moved it");
    assert_eq!(fx.app.document_state.projects[0].path, old_file);
    assert!(fx.app.ui_state.rename_dialog.is_some(), "dialog stays open");
    let done = completion(task);
    assert!(new_file.exists() && !old_file.exists());
    assert_eq!(
        fx.app.document_state.projects[0].path, old_file,
        "memory follows only the completion"
    );
    run_task(&mut fx.app, iced::Task::done(done));
    assert_eq!(fx.app.document_state.projects[0].path, new_file);
    assert!(fx.app.ui_state.rename_dialog.is_none());
    assert!(fx.app.document_state.pending_path_ops.is_empty());
}

/// A copy an earlier run left of the project's unsaved edits.
fn earlier_copy(fx: &mut Fixture, recovery: &Path, project_file: &Path) {
    let autosave = &mut fx.app.document_state.autosave;
    autosave.set_dir(Some(recovery.to_path_buf()));
    sidecar::write(recovery, project_file, b"crash edits").expect("copy");
}

#[test]
fn an_earlier_runs_copy_of_the_project_follows_its_file() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let new_file = old_file.with_file_name("Bar.snxprj");
    let recovery = root.path().join("recovery");
    earlier_copy(&mut fx, &recovery, &old_file);

    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    run_task(&mut fx.app, task);

    assert!(new_file.is_file(), "the file moved");
    assert_eq!(
        std::fs::read(sidecar::sidecar_path(&recovery, &new_file)).expect("under the new key"),
        b"crash edits"
    );
    assert!(!sidecar::sidecar_path(&recovery, &old_file).exists());
}

#[test]
fn this_runs_copy_of_an_edited_project_follows_its_file() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let new_file = old_file.with_file_name("Bar.snxprj");
    let recovery = root.path().join("recovery");
    let docs = &mut fx.app.document_state;
    docs.autosave.set_dir(Some(recovery.clone()));
    docs.mark_document_dirty(&old_file);
    fx.app.ui_state.autosave_enabled = true;
    let tick = fx.app.update(Message::Autosave(AutosaveMsg::Ticked));
    run_task(&mut fx.app, tick);
    let copy = std::fs::read(sidecar::sidecar_path(&recovery, &old_file)).expect("a copy");

    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    run_task(&mut fx.app, task);

    assert_eq!(
        std::fs::read(sidecar::sidecar_path(&recovery, &new_file)).expect("under the new key"),
        copy
    );
    assert!(!sidecar::sidecar_path(&recovery, &old_file).exists());
}

/// The folder follows the project here, so the file moves twice.
#[test]
fn an_earlier_runs_copy_of_the_project_follows_its_folder() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    let old_file = fx.folder.join("Foo.snxprj");
    let new_file = root.path().join("Bar").join("Bar.snxprj");
    let recovery = root.path().join("recovery");
    earlier_copy(&mut fx, &recovery, &old_file);

    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    run_task(&mut fx.app, task);

    assert!(new_file.is_file(), "the folder moved");
    assert_eq!(
        std::fs::read(sidecar::sidecar_path(&recovery, &new_file)).expect("under the new key"),
        b"crash edits"
    );
    assert!(!sidecar::sidecar_path(&recovery, &old_file).exists());
}

#[test]
fn the_paths_are_held_until_the_move_is_reported() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let new_file = old_file.with_file_name("Bar.snxprj");

    let task = submit_rename(&mut fx.app, &old_file, "Bar");

    let held = (
        fx.app.refuse_while_path_op(&old_file, "saved").is_err(),
        fx.app.refuse_while_path_op(&new_file, "saved").is_err(),
        fx.app
            .refuse_start_while_path_op(&old_file, "renamed")
            .is_err(),
    );
    run_task(&mut fx.app, task);
    assert_eq!(held, (true, true, true));
    assert!(fx.app.document_state.pending_path_ops.is_empty());
    assert!(fx.app.refuse_while_path_op(&new_file, "saved").is_ok());
}

#[test]
fn a_move_that_fails_leaves_the_project_and_says_why() {
    let _ = crate::diagnostics::init_logging();
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    // The file vanishes before the worker moves it.
    std::fs::remove_file(&old_file).expect("remove");
    let since = crate::diagnostics::newest_entry_id();

    run_task(&mut fx.app, task);

    let dialog_error = fx
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| d.error.clone());
    assert!(
        dialog_error.is_some_and(|e| e.starts_with("Rename failed")),
        "the dialog says why"
    );
    assert_eq!(fx.app.document_state.projects[0].path, old_file);
    assert!(fx.app.document_state.pending_path_ops.is_empty());
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| { Some(e.id) > since && e.message.contains("was not renamed") })
    );
}

#[test]
fn a_project_closed_while_the_file_moves_is_reported_not_rekeyed() {
    let _ = crate::diagnostics::init_logging();
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let new_file = old_file.with_file_name("Bar.snxprj");
    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    fx.app.document_state.projects.clear();
    let since = crate::diagnostics::newest_entry_id();

    run_task(&mut fx.app, task);

    assert!(new_file.exists(), "the move itself happened");
    assert!(fx.app.ui_state.rename_dialog.is_none());
    assert!(fx.app.document_state.pending_path_ops.is_empty());
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| { Some(e.id) > since && e.message.contains("closed or moved meanwhile") })
    );
}

/// Cancel the project rename, then open Rename on a sheet (another file).
fn reopen_dialog_for_another_file(fx: &mut Fixture, other: &Path) {
    fx.app.ui_state.rename_dialog = Some(Box::new(crate::app::RenameDialogState {
        project_id: None,
        target_path: other.to_path_buf(),
        tree_path: vec![0],
        buffer: "half_typed".to_string(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
}

#[test]
fn a_failed_move_does_not_blame_a_dialog_reopened_for_another_file() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    let sheet = fx.sheet.clone();
    reopen_dialog_for_another_file(&mut fx, &sheet);
    std::fs::remove_file(&old_file).expect("remove");

    run_task(&mut fx.app, task);

    let dialog = fx
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .expect("sheet dialog");
    assert!(dialog.error.is_none(), "{:?}", dialog.error);
    let notice = fx.app.document_view.error_notice.as_ref().expect("notice");
    assert!(
        notice.detail.render_en_us().contains("Rename failed"),
        "{}",
        notice.detail.render_en_us()
    );
}

#[test]
fn a_finished_move_does_not_close_a_dialog_reopened_for_another_file() {
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let task = submit_rename(&mut fx.app, &old_file, "Bar");
    let sheet = fx.sheet.clone();
    reopen_dialog_for_another_file(&mut fx, &sheet);

    run_task(&mut fx.app, task);

    let dialog = fx
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .expect("sheet dialog kept");
    assert_eq!(dialog.buffer, "half_typed");
    assert_eq!(
        fx.app.document_state.projects[0].path,
        old_file.with_file_name("Bar.snxprj")
    );
}

/// Whether the new name is taken is answered by the worker, right before the
/// move, not by a stat in `update`; the project already there is never
/// overwritten.
#[test]
fn a_taken_project_name_is_refused_by_the_worker_and_nothing_is_overwritten() {
    let _ = crate::diagnostics::init_logging();
    let root = tempfile::tempdir().expect("tempdir");
    let (mut fx, old_file) = file_only(root.path());
    let taken = old_file.with_file_name("Bar.snxprj");
    std::fs::write(&taken, b"another project").expect("other project");

    let task = submit_rename(&mut fx.app, &old_file, "Bar");

    let said_in_update = fx
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| d.error.clone());
    assert_eq!(said_in_update, None, "update did not stat the new name");
    run_task(&mut fx.app, task);

    let dialog_error = fx
        .app
        .ui_state
        .rename_dialog
        .as_ref()
        .and_then(|d| d.error.clone());
    assert!(
        dialog_error.is_some_and(|e| e.contains("already exists")),
        "the dialog says why"
    );
    assert!(old_file.exists(), "the project did not move");
    assert_eq!(std::fs::read(&taken).expect("kept"), b"another project");
    assert_eq!(fx.app.document_state.projects[0].path, old_file);
    assert!(fx.app.document_state.pending_path_ops.is_empty());
}
