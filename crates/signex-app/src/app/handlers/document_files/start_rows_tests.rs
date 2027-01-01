//! #2696, mockup row 3: the Start screen project row menu's Show in Folder,
//! Copy Path, Remove from Recent and Locate… picks.

use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::recent_projects::RecentProjects;
use crate::start_screen::{StartRowKind, StartRowMenu, StartScreenMsg, message};
use crate::task_driver::TaskDriver;
use crate::test_scope::TestScope;

/// An app booted from the prefs of this thread's config root, so a test
/// that begins a [`TestScope`] first sees no other test's pins (#4133).
fn app_with(recent: &[PathBuf], pinned: &[PathBuf]) -> Signex {
    let (mut app, _task) = Signex::new();
    app.configure_headless(Default::default());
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
    // The launch runs on a worker; its failure is said when the answer
    // comes back through `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    settle(&mut app, StartScreenMsg::ShowInFolderClicked(path));
    assert_eq!(caught.count(needle), 1);
}

/// Remove from Recent leaves a pinned project pinned and the others
/// listed.
#[test]
fn remove_from_recent_keeps_the_pin_and_the_other_entries() {
    let _scope = TestScope::begin();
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
    let _scope = TestScope::begin();
    let gone = PathBuf::from("/work/gone.snxprj");
    let mut app = app_with(&[], std::slice::from_ref(&gone));
    app.ui_state.pinned_projects.set_missing(&gone, true);
    // The headless dialog has no answer: it is refused, as a cancel.
    settle(&mut app, StartScreenMsg::LocateClicked(gone.clone()));
    assert_eq!(
        app.ui_state.pinned_projects.entries(),
        std::slice::from_ref(&gone)
    );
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
    let _scope = TestScope::begin();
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
    assert_eq!(
        app.ui_state.pinned_projects.entries(),
        std::slice::from_ref(&moved)
    );
    assert_eq!(app.ui_state.project_thumbnails.get(&moved), Some(&render));
    assert!(app.ui_state.project_thumbnails.get(&gone).is_none());
}

/// #2696: the start-up check marks a recent project whose file is gone, as
/// the pins are marked; one on disk is not marked. Locate… on it clears the
/// mark with the entry it replaces.
#[test]
fn a_recent_project_gone_at_start_up_is_marked_until_it_is_located() {
    let dir = tempfile::tempdir().expect("tempdir");
    let here = dir.path().join("here.snxprj");
    std::fs::write(&here, b"{}").expect("file");
    let mut app = app_with(&[here, dir.path().join("gone.snxprj")], &[]);
    let listed = app.ui_state.recent_projects.entries().to_vec();
    let (here, gone) = (listed[0].clone(), listed[1].clone());
    let check = app.check_recent_projects();
    TaskDriver::new().settle(&mut app, check).expect("settles");
    let missing = &app.ui_state.start_screen.missing_recent;
    assert!(missing.contains(&gone), "{missing:?}");
    assert!(!missing.contains(&here), "{missing:?}");

    let moved = dir.path().join("moved.snxprj");
    std::fs::write(&moved, b"{}").expect("file");
    let moved = RecentProjects::spelling_of(&moved);
    let _task = app.update(message(StartScreenMsg::ProjectLocated {
        old: gone.clone(),
        located: Some(Ok(moved.clone())),
    }));
    assert_eq!(app.ui_state.recent_projects.entries(), [here, moved]);
    assert!(app.ui_state.start_screen.missing_recent.is_empty());
}

/// #3749 (app-rest-3): a project that moved is spelled once on the update
/// thread, not once per list it is on.
#[test]
fn a_moved_project_is_spelled_once() {
    use crate::recent_projects::CANONICALISED;
    let dir = tempfile::tempdir().expect("tempdir");
    let old = dir.path().join("old.snxprj");
    std::fs::write(&old, b"{}").expect("file");
    let mut app = app_with(std::slice::from_ref(&old), &[]);
    let old = app.ui_state.recent_projects.entries()[0].clone();
    let new = dir.path().join("new.snxprj");
    std::fs::write(&new, b"{}").expect("file");
    let before = CANONICALISED.with(std::cell::Cell::get);

    let _task = app.replace_recent_project(&old, &new);

    assert_eq!(CANONICALISED.with(std::cell::Cell::get) - before, 1);
    let listed = RecentProjects::spelling_of(&new);
    assert_eq!(app.ui_state.recent_projects.entries(), [listed]);
}

/// #3749 (app-rest-3): a project that opened is listed as given with no
/// disk read on the update thread; the spelling the worker read then takes
/// its place, and that spelling is no longer marked missing.
#[test]
fn an_opened_project_is_spelled_off_the_update_thread() {
    use crate::app::{FileMsg, Message};
    use crate::recent_projects::CANONICALISED;
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("sub")).expect("sub folder");
    let given = dir.path().join("sub").join("..").join("opened.snxprj");
    std::fs::write(&given, b"{}").expect("file");
    let mut app = app_with(&[], &[]);
    let before = CANONICALISED.with(std::cell::Cell::get);

    let _task = app.record_recent_project(&given);

    assert_eq!(CANONICALISED.with(std::cell::Cell::get) - before, 0);
    assert_eq!(
        app.ui_state.recent_projects.entries(),
        std::slice::from_ref(&given)
    );
    let spelled = RecentProjects::spelling_of(&given);
    let missing = &mut app.ui_state.start_screen.missing_recent;
    missing.insert(spelled.clone());
    let _task = app.update(Message::File(FileMsg::RecentProjectSpelled {
        given,
        spelled: Ok(spelled.clone()),
    }));
    assert_eq!(
        app.ui_state.recent_projects.entries(),
        std::slice::from_ref(&spelled)
    );
    assert!(!app.ui_state.start_screen.missing_recent.contains(&spelled));
}

/// A check answer naming a project no longer on the recent list marks
/// nothing.
#[test]
fn a_late_recent_check_marks_only_what_is_still_listed() {
    let listed = PathBuf::from("/work/listed.snxprj");
    let mut app = app_with(std::slice::from_ref(&listed), &[]);
    let answer = vec![listed.clone(), PathBuf::from("/work/removed.snxprj")];
    let _task = app.update(message(StartScreenMsg::RecentChecked(Ok(answer))));
    let missing: Vec<_> = app
        .ui_state
        .start_screen
        .missing_recent
        .iter()
        .cloned()
        .collect();
    assert_eq!(missing, [listed]);
}

/// A Locate… check whose worker died is said in Messages with the file
/// picked, and changes nothing.
#[test]
fn a_failed_locate_check_is_said_in_messages() {
    let scope = TestScope::begin();
    let gone = PathBuf::from("/work/zq2696-locate/gone.snxprj");
    let mut app = app_with(&[], std::slice::from_ref(&gone));
    let needle = "zq2696-locate";
    let before = scope.count(needle);
    let _task = app.update(message(StartScreenMsg::LocateCheckFailed {
        picked: gone.clone(),
        reason: "the worker panicked".to_string(),
    }));
    assert_eq!(scope.count(needle), before + 1);
    assert_eq!(app.ui_state.pinned_projects.entries(), [gone]);
}

/// Pin `pin` through the Start screen and run its write to the prefs file,
/// as the app does.
fn pin_and_persist(app: &mut Signex, pin: &Path) {
    settle(app, StartScreenMsg::ProjectPinned(pin.to_path_buf()));
    assert!(app.ui_state.pinned_projects.contains(pin));
}

/// #4133 proof: a pin persisted under a scope is in the prefs file of that
/// scope's root, and an app booted again under the same scope reads it, so
/// a boot does read the prefs a test persisted.
#[test]
fn a_pin_persisted_under_a_scope_seeds_a_boot_under_that_scope_plant() {
    let scope = TestScope::begin();
    let pin = PathBuf::from("/work/zq4133-same-scope.snxprj");
    pin_and_persist(&mut app_with(&[], &[]), &pin);
    let prefs_file = scope.config_root().join("prefs.json");
    let prefs = std::fs::read_to_string(&prefs_file).expect("prefs");
    assert!(prefs.contains("zq4133-same-scope"), "{prefs}");

    let (again, _task) = Signex::new();
    assert!(again.ui_state.pinned_projects.contains(&pin));
}

/// #4133: the same pin persisted under one scope is not in an app booted
/// under a fresh one: the scope is what keeps tests apart.
#[test]
fn a_pin_persisted_under_one_scope_is_not_in_a_boot_under_another() {
    let first = TestScope::begin();
    let pin = PathBuf::from("/work/zq4133-other-scope.snxprj");
    pin_and_persist(&mut app_with(&[], &[]), &pin);

    let fresh = TestScope::begin();
    assert_ne!(fresh.config_root(), first.config_root());
    let (other, _task) = Signex::new();
    assert!(!other.ui_state.pinned_projects.contains(&pin));
}
