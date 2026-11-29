//! #2696, mockup row 3: the Start screen project row menu's Show in Folder,
//! Copy Path, Remove from Recent and Locate… picks.

use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::recent_projects::RecentProjects;
use crate::start_screen::{StartRowKind, StartRowMenu, StartScreenMsg, message};
use crate::task_driver::TaskDriver;

fn app_with(recent: &[PathBuf], pinned: &[PathBuf]) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.io = crate::io_ports::IoPorts::headless(Default::default());
    app.ui_state.recent_projects = RecentProjects::from_paths(recent.iter().cloned());
    for path in pinned {
        app.ui_state.pinned_projects.pin(path);
    }
    app
}

/// Send `msg` through `update` and run every task it starts.
fn settle(app: &mut Signex, msg: StartScreenMsg) {
    TaskDriver::new().send(app, message(msg)).expect("settles");
}

fn open_menu(app: &mut Signex, path: &Path) {
    app.interaction_state.start_row_menu = Some(StartRowMenu {
        path: path.to_path_buf(),
        kind: StartRowKind::Project,
        x: 10.0,
        y: 10.0,
    });
}

/// Every pick closes the menu first.
#[test]
fn each_pick_closes_the_row_menu() {
    let path = PathBuf::from("/work/menu.snxprj");
    for pick in [
        StartScreenMsg::CopyPathClicked(path.clone()),
        StartScreenMsg::RemoveFromRecentClicked(path.clone()),
        StartScreenMsg::ShowInFolderClicked(path.clone()),
        StartScreenMsg::LocateClicked(path.clone()),
    ] {
        let mut app = app_with(std::slice::from_ref(&path), &[]);
        open_menu(&mut app, &path);
        let _task = app.update(message(pick.clone()));
        assert!(
            app.interaction_state.start_row_menu.is_none(),
            "{pick:?} left the menu open"
        );
    }
}

/// Show in Folder runs the launch off the UI thread; a launch that fails
/// (here a headless run's refusal) is said in Messages with the path.
#[test]
fn a_failed_show_in_folder_is_said_in_messages() {
    let path = PathBuf::from("/work/zq2696-folder/shown.snxprj");
    let mut app = app_with(std::slice::from_ref(&path), &[]);
    let needle = "zq2696-folder";
    let before = crate::diagnostics::logged_count(needle);
    settle(&mut app, StartScreenMsg::ShowInFolderClicked(path));
    assert_eq!(crate::diagnostics::logged_count(needle), before + 1);
}

/// Remove from Recent leaves a pinned project pinned and the others
/// listed.
#[test]
fn remove_from_recent_keeps_the_pin_and_the_other_entries() {
    let (a, b) = (
        PathBuf::from("/work/a.snxprj"),
        PathBuf::from("/work/b.snxprj"),
    );
    let mut app = app_with(&[a.clone(), b.clone()], std::slice::from_ref(&a));
    let _task = app.update(message(StartScreenMsg::RemoveFromRecentClicked(a.clone())));
    assert_eq!(app.ui_state.recent_projects.entries(), [b]);
    assert_eq!(app.ui_state.pinned_projects.entries(), [a]);
}

/// A cancelled Locate… dialog changes nothing, and an answer for a project
/// no longer listed is dropped.
#[test]
fn a_cancelled_or_stale_locate_changes_nothing() {
    let gone = PathBuf::from("/work/gone.snxprj");
    let mut app = app_with(&[], std::slice::from_ref(&gone));
    app.ui_state.pinned_projects.set_missing(&gone, true);
    // The headless dialog has no answer: it is refused, as a cancel.
    settle(&mut app, StartScreenMsg::LocateClicked(gone.clone()));
    assert_eq!(app.ui_state.pinned_projects.entries(), [gone.clone()]);
    assert!(app.ui_state.pinned_projects.is_missing(&gone));

    let elsewhere = PathBuf::from("/work/elsewhere.snxprj");
    let _task = app.update(message(StartScreenMsg::ProjectLocated {
        old: PathBuf::from("/work/never-listed.snxprj"),
        located: Some(Ok(elsewhere.clone())),
    }));
    assert_eq!(app.ui_state.pinned_projects.entries(), [gone]);
    assert!(!app.ui_state.pinned_projects.contains(&elsewhere));
}

/// A located project's preview kept this session follows it to its new
/// path.
#[test]
fn a_located_project_keeps_its_preview_this_session() {
    let dir = tempfile::tempdir().expect("tempdir");
    let gone = dir.path().join("gone.snxprj");
    let mut app = app_with(&[], std::slice::from_ref(&gone));
    let render = std::sync::Arc::new(crate::project_thumbnail::Thumbnail {
        kind: crate::project_thumbnail::ThumbnailKind::Board,
        view_box: [1000.0, 500.0],
        primitives: Vec::new(),
    });
    app.ui_state
        .project_thumbnails
        .insert(gone.clone(), std::sync::Arc::clone(&render));
    let moved = dir.path().join("moved.snxprj");
    std::fs::write(&moved, b"{}").expect("file");
    let moved = RecentProjects::spelling_of(&moved);
    let _task = app.update(message(StartScreenMsg::ProjectLocated {
        old: gone.clone(),
        located: Some(Ok(moved.clone())),
    }));
    assert_eq!(app.ui_state.pinned_projects.entries(), [moved.clone()]);
    assert_eq!(app.ui_state.project_thumbnails.get(&moved), Some(&render));
    assert!(app.ui_state.project_thumbnails.get(&gone).is_none());
}
