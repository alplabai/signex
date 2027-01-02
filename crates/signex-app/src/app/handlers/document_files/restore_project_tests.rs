//! app-handlers-1-3 (#3734): a History restore resolves its repository and the
//! file's path inside it through the same owning project the commit queue
//! uses, so nested projects and a differently cased spelling both work.

use std::path::{Path, PathBuf};

use signex_types::path_key::CaseFold;

use super::restore_commit_tests::{commit_revision, footprint_text, open_editor, run_task};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::PanelMsg;

fn open_footprint_tab(app: &mut Signex, path: &Path) {
    let kind = TabKind::FootprintEditor(path.to_path_buf());
    open_editor(app, path, &kind);
    app.document_state.tabs.push(TabInfo {
        title: "part".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    app.document_state.active_tab = 0;
    // The History panel shows this file's list, as a finished load leaves it.
    app.document_view.history.active_path = app.history_target_path();
    app.document_view.history.mode = crate::panels::history::HistoryRenderMode::Ready;
}

fn click_restore(app: &mut Signex, sha: &str) -> iced::Task<Message> {
    app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::HistoryRestoreClicked { sha: sha.into() },
    )))
}

/// On a folding volume a path spelled in another case belongs to the project,
/// so the restore starts instead of ending in a silent no-op.
#[test]
fn a_restore_of_a_differently_cased_path_starts_on_a_folding_volume() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("Proj");
    let mut app = app_workspace(&root.to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    app.document_state.projects[0].case_fold = CaseFold::from_probe(true);
    let spelled = dir.path().join("proj").join("Sub").join("part.snxfpt");
    open_footprint_tab(&mut app, &spelled);

    let needle = format!("{} does not belong", spelled.display());
    // The click is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    let task = click_restore(&mut app, "abc");

    assert!(task.units() > 0, "the restore worker was not started");
    assert_eq!(caught.count(&needle), 0);
}

/// With nested open projects the restore reads and commits in the deepest
/// owner's repository, and records the file relative to it.
#[test]
fn a_restore_in_a_nested_project_commits_to_the_inner_repository() {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("tempdir");
    let inner = dir.path().join("inner");
    std::fs::create_dir_all(&inner).expect("inner dir");
    let path: PathBuf = inner.join("part.snxfpt");
    let old = footprint_text("old");
    let sha = commit_revision(&inner, &path, &old);
    commit_revision(&inner, &path, &footprint_text("new"));

    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    let mut project = app.document_state.projects[0].clone();
    project.id = app.document_state.mint_project_id();
    project.path = inner.join("Inner.snxprj");
    project.data.dir = inner.to_string_lossy().into_owned();
    project.data.enable_git = true;
    app.document_state.projects.push(project);
    open_footprint_tab(&mut app, &path);
    crate::test_adapter::saves_to_disk(&mut app);

    let task = click_restore(&mut app, &sha);
    run_task(&mut app, task);
    // The queued "Restore" commit runs through `update`'s own drain.
    let task = app.drain_pending_git_commits();
    run_task(&mut app, task);

    assert_eq!(std::fs::read_to_string(&path).expect("read"), old);
    let repo = git2::Repository::open(&inner).expect("inner repo");
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    assert_eq!(
        head.message().unwrap_or_default().lines().next(),
        Some("Restore part.snxfpt")
    );
    assert!(
        !dir.path().join(".git").exists(),
        "no outer repository was made"
    );
}
