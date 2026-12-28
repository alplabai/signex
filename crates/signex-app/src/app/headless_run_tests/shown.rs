//! "Showing is possible" and "a dialog can be asked" rows: in a headless
//! run Show in Folder is refused, Locate… needs `located`, and Paste
//! Special pastes at once instead of opening Smart Paste. The window rows sit next to the commands' own tests
//! (`start_project_operand_tests`, `images::tests_edit`) and here.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;

use super::{into_headless_run, run_here};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{PasteIntent, PasteRequest, Signex};
use crate::keymap::AppCommandId;
use crate::recent_projects::RecentProjects;

const PROJECT_BODY: &[u8] = br#"{"name":"p","dir":"","schematic_root":null,"pcb_file":null}"#;

/// A project file `name` in `dir` (when `on_disk`), spelled as the lists
/// spell it.
fn project(dir: &Path, name: &str, on_disk: bool) -> PathBuf {
    let path = dir.join(name);
    if on_disk {
        std::fs::write(&path, PROJECT_BODY).expect("project file");
    }
    RecentProjects::spelling_of(&path)
}

/// A headless run with `project` pinned runs `id` on it, as the CLI does;
/// its task is dropped.
fn headless_outcome(id: &str, project: &Path) -> CommandOutcome {
    let mut app = into_headless_run(Signex::new().0);
    app.ui_state.pinned_projects.pin(project);
    let command = AppCommandId::new(id).expect("a catalog id");
    let operand = format!("path={}", project.display());
    let args = CommandArgs::parse_operands(&command, &[&operand]).expect("operands parse");
    app.dispatch_command_headless(&command, args).0
}

/// Paste Special asked by the person, not an agent.
fn persons_paste_special() -> PasteRequest {
    PasteRequest {
        intent: PasteIntent::SmartPaste,
        epoch: 0,
        path: None,
        dialog: 0,
        from_agent: false,
    }
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    match name {
        "shown_show_project_in_folder" => {
            let dir = tempfile::tempdir().expect("tempdir");
            let listed = project(dir.path(), "shown.snxprj", true);
            match headless_outcome("show_project_in_folder", &listed) {
                CommandOutcome::Disabled { reason } => assert_eq!(
                    reason.render_en_us(),
                    "`show_project_in_folder` only works in a window"
                ),
                other => panic!("not refused: {other:?}"),
            }
        }
        "shown_locate_project" => {
            let dir = tempfile::tempdir().expect("tempdir");
            let gone = project(dir.path(), "gone.snxprj", false);
            match headless_outcome("locate_project", &gone) {
                CommandOutcome::Disabled { reason } => {
                    let said = reason.render_en_us();
                    assert!(said.contains("`located`"), "{said}");
                }
                other => panic!("not refused: {other:?}"),
            }
        }
        "shown_smart_paste" => {
            let app = into_headless_run(Signex::new().0);
            assert!(!app.smart_paste_opens_dialog(&persons_paste_special()));
        }
        _ => return false,
    }
    true
}

#[test]
fn show_project_in_folder_in_a_headless_run_is_refused() {
    run_here("shown_show_project_in_folder");
}

#[test]
fn locate_project_in_a_headless_run_needs_located() {
    run_here("shown_locate_project");
}

#[test]
fn paste_special_in_a_headless_run_pastes_without_the_smart_paste_dialog() {
    run_here("shown_smart_paste");
}

#[test]
fn paste_special_at_the_window_opens_the_smart_paste_dialog() {
    let (app, _boot) = Signex::new();
    assert!(app.smart_paste_opens_dialog(&persons_paste_special()));
}
