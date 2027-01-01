//! #2696, mockup row 3: the Start screen project row commands do what the
//! row menu's picks do, for a recent or pinned project only.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::keymap::AppCommandId;
use crate::recent_projects::RecentProjects;
use crate::start_screen::{StartScreenMsg, message};
use crate::task_driver::TaskDriver;

const PROJECT_BODY: &[u8] = br#"{"name":"p","dir":"","schematic_root":null,"pcb_file":null}"#;

const NOT_LISTED: &str = "is not a recent or pinned project";

const COMMANDS: [&str; 4] = [
    "show_project_in_folder",
    "copy_project_path",
    "remove_recent_project",
    "locate_project",
];

/// An app whose launches are refused and dialogs answered from arguments,
/// with `recent` on the recent list and `pinned` pinned.
fn app_with(recent: &[PathBuf], pinned: &[PathBuf]) -> Signex {
    let (mut app, _task) = Signex::new();
    app.configure_headless(Default::default());
    app.ui_state.recent_projects = RecentProjects::from_paths(recent.iter().cloned());
    for path in pinned {
        app.ui_state.pinned_projects.pin(path);
    }
    app
}

/// Run `id` on `path` (and `located`, when given) headless; its tasks run
/// on `driver`.
fn run(
    app: &mut Signex,
    driver: &mut TaskDriver,
    id: &str,
    path: &Path,
    located: Option<&Path>,
) -> CommandOutcome {
    let mut operands = vec![format!("path={}", path.display())];
    if let Some(located) = located {
        operands.push(format!("located={}", located.display()));
    }
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    driver.settle(app, task).expect("settles");
    outcome
}

/// Send the Start screen event `msg` through `update`; its tasks run on
/// `driver`.
fn send(app: &mut Signex, driver: &mut TaskDriver, msg: StartScreenMsg) {
    driver.send(app, message(msg)).expect("settles");
}

fn answer(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// A project file `name` in `dir`, spelled as the lists spell it.
fn project(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, PROJECT_BODY).expect("project file");
    RecentProjects::spelling_of(&path)
}

#[test]
fn a_path_that_is_neither_recent_nor_pinned_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let listed = project(dir.path(), "listed.snxprj");
    let stranger = project(dir.path(), "stranger.snxprj");
    let mut app = app_with(std::slice::from_ref(&listed), &[]);
    let mut driver = TaskDriver::new();
    for id in COMMANDS {
        let said = refusal(run(&mut app, &mut driver, id, &stranger, None));
        assert!(said.contains(NOT_LISTED), "{id}: {said}");
    }
    assert_eq!(app.ui_state.recent_projects.entries(), [listed]);
}

/// Copy Path from the command and from the menu put the same path on the
/// clipboard.
#[test]
fn copy_project_path_puts_the_path_on_the_clipboard_as_the_menu_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let listed = project(dir.path(), "copied.snxprj");
    let mut app = app_with(std::slice::from_ref(&listed), &[]);
    let shown = listed.display().to_string();
    let mut driver = TaskDriver::new();
    let outcome = run(&mut app, &mut driver, "copy_project_path", &listed, None);
    assert_eq!(answer(outcome)["copied"], true);
    assert_eq!(driver.clipboard_text(), Some(shown.as_str()));

    let mut menu = TaskDriver::new();
    let pick = StartScreenMsg::CopyPathClicked(listed);
    send(&mut app, &mut menu, pick);
    assert_eq!(menu.clipboard_text(), Some(shown.as_str()));
}

/// Show in Folder from a headless run answers the paths and launches
/// nothing.
#[test]
fn show_project_in_folder_answers_the_paths_and_a_headless_run_launches_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let listed = project(dir.path(), "shown.snxprj");
    let mut app = app_with(&[], std::slice::from_ref(&listed));
    let mut driver = TaskDriver::new();
    let id = "show_project_in_folder";
    let said = answer(run(&mut app, &mut driver, id, &listed, None));
    let folder = listed.parent().expect("a folder");
    assert_eq!(said["path"], serde_json::json!(listed));
    assert_eq!(said["folder"], serde_json::json!(folder));
    assert_eq!(said["shown"], false);
}

/// `id` on `project`, pinned, in an app at the window; its task is dropped
/// unrun, since it would open the file manager or a dialog.
fn run_at_the_window(id: &str, project: &Path) -> CommandOutcome {
    let (mut app, _boot) = Signex::new();
    app.ui_state.pinned_projects.pin(project);
    let command = AppCommandId::new(id).expect("a catalog id");
    let operand = format!("path={}", project.display());
    let args = CommandArgs::parse_operands(&command, &[&operand]).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

/// Show in Folder at the window answers that the file manager shows it.
#[test]
fn show_project_in_folder_at_the_window_answers_that_the_folder_is_shown() {
    let dir = tempfile::tempdir().expect("tempdir");
    let listed = project(dir.path(), "shown.snxprj");
    let said = answer(run_at_the_window("show_project_in_folder", &listed));
    assert_eq!(said["shown"], true);
}

/// Locate… at the window asks with its dialog: `located` is not needed.
#[test]
fn locate_project_at_the_window_starts_without_located() {
    let dir = tempfile::tempdir().expect("tempdir");
    let gone = dir.path().join("gone.snxprj");
    let said = answer(run_at_the_window("locate_project", &gone));
    assert_eq!(said["started"], true);
    assert_eq!(said["located"], serde_json::Value::Null);
}

/// Remove from Recent from the command, as from the menu: the project
/// leaves the recent list and keeps its pin. A project only pinned is not
/// on the recent list, so the command refuses it.
#[test]
fn remove_recent_project_takes_the_project_off_the_recent_list_and_keeps_its_pin() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = project(dir.path(), "a.snxprj");
    let b = project(dir.path(), "b.snxprj");
    let mut app = app_with(&[a.clone(), b.clone()], std::slice::from_ref(&a));
    let mut driver = TaskDriver::new();
    let outcome = run(&mut app, &mut driver, "remove_recent_project", &a, None);
    assert_eq!(answer(outcome)["removed"], true);
    assert_eq!(
        app.ui_state.recent_projects.entries(),
        std::slice::from_ref(&b)
    );
    assert!(app.ui_state.pinned_projects.contains(&a), "the pin stays");

    let outcome = run(&mut app, &mut driver, "remove_recent_project", &a, None);
    assert!(refusal(outcome).contains(NOT_LISTED));

    let pick = StartScreenMsg::RemoveFromRecentClicked(b);
    send(&mut app, &mut driver, pick);
    assert!(app.ui_state.recent_projects.entries().is_empty());
}

/// Locate… from the command: the missing pinned project follows the file
/// it moved to, in place, in both lists, and is no longer missing. A
/// headless run needs `located`.
#[test]
fn locate_project_points_the_missing_project_at_its_moved_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let gone = dir.path().join("gone.snxprj");
    let other = project(dir.path(), "other.snxprj");
    let both = [gone.clone(), other.clone()];
    let mut app = app_with(&both, &[other.clone(), gone.clone()]);
    app.ui_state.pinned_projects.set_missing(&gone, true);
    let mut driver = TaskDriver::new();

    let said = refusal(run(&mut app, &mut driver, "locate_project", &gone, None));
    assert!(said.contains("`located`"), "{said}");

    let moved = project(dir.path(), "moved.snxprj");
    let located = Some(moved.as_path());
    let outcome = run(&mut app, &mut driver, "locate_project", &gone, located);
    assert_eq!(answer(outcome)["started"], true);
    let pinned = app.ui_state.pinned_projects.entries();
    assert_eq!(pinned, [other.clone(), moved.clone()]);
    assert!(!app.ui_state.pinned_projects.is_missing(&moved));
    assert_eq!(app.ui_state.recent_projects.entries(), [moved, other]);
}

/// A located file that is not a project on disk changes nothing and is
/// said in Messages.
#[test]
fn locating_a_file_that_is_not_a_project_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let gone = dir.path().join("gone-zq2696.snxprj");
    let mut app = app_with(&[], std::slice::from_ref(&gone));
    app.ui_state.pinned_projects.set_missing(&gone, true);
    let not_a_project = dir.path().join("notes-zq2696.txt");
    std::fs::write(&not_a_project, b"hello").expect("file");
    let needle = "notes-zq2696.txt";
    // The located file is refused with the app, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let mut driver = TaskDriver::new();
    let located = Some(not_a_project.as_path());
    let outcome = run(&mut app, &mut driver, "locate_project", &gone, located);
    answer(outcome);
    assert_eq!(
        app.ui_state.pinned_projects.entries(),
        std::slice::from_ref(&gone)
    );
    assert!(app.ui_state.pinned_projects.is_missing(&gone));
    assert_eq!(caught.count(needle), 1);
}

/// Without operands each command says what it needs and where a person
/// finds it.
#[test]
fn without_operands_each_command_names_the_start_screen_row() {
    for id in COMMANDS {
        let command = AppCommandId::new(id).expect("a catalog id");
        let reason = super::operand_handlers::needs_operands_reason(&command).expect(id);
        assert!(reason.contains("Start screen"), "{id}: {reason}");
    }
}
