//! The board glTF export reads the project's closed sheets to decide which
//! parts are fitted. A headless run reads them only inside the project
//! folder, and a sheet it cannot take refuses the export, named, with
//! nothing written. A person at the window reads a linked sheet.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::schematic::SchematicSheet;

use super::confine::outside_board;
use super::{into_headless_run, run_here};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::keymap::AppCommandId;

/// The project's root sheet.
const ROOT: &str = "top.snxsch";
/// The child sheet the root places in [`linked_child`].
#[cfg(unix)]
const CHILD: &str = "child.snxsch";
/// The reference the root places in [`escaping_child`].
const ESCAPING: &str = "../x.snxsch";

/// A project in its own folder under a root folder, its board open and its
/// root sheet [`ROOT`] on disk, not open.
struct GlbProject {
    root: tempfile::TempDir,
    dir: PathBuf,
    app: Signex,
    board: PathBuf,
}

fn write_sheet(path: &Path, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(path, text).expect("write sheet");
}

/// A project whose root sheet places the child sheet `child`.
fn project_placing(child: &str) -> GlbProject {
    let root = tempfile::tempdir().expect("root");
    let dir = root.path().join("project");
    std::fs::create_dir(&dir).expect("project folder");
    write_sheet(&dir.join(ROOT), sheet_with_net("X1", "N", &[child]));
    let mut app = app_workspace(&dir.to_string_lossy(), &[ROOT]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let board = dir.join("board.snxpcb");
    app.open_pcb_tab(board.clone(), "board".into(), outside_board());
    GlbProject {
        root,
        dir,
        app,
        board,
    }
}

/// [`CHILD`] in the project folder is a link to a readable sheet one
/// folder up, out of the project folder.
#[cfg(unix)]
fn linked_child() -> GlbProject {
    let project = project_placing(CHILD);
    let outside = project.root.path().join("outside-child.snxsch");
    write_sheet(&outside, sheet_with_net("R9", "N", &[]));
    std::os::unix::fs::symlink(&outside, project.dir.join(CHILD)).expect("child link");
    project
}

/// The root places [`ESCAPING`], a readable sheet one folder up.
fn escaping_child() -> GlbProject {
    let project = project_placing(ESCAPING);
    write_sheet(
        &project.root.path().join("x.snxsch"),
        sheet_with_net("R9", "N", &[]),
    );
    project
}

/// The command and its operands: the export of `board` to `file`.
fn export_args(board: &Path, file: &Path) -> (AppCommandId, CommandArgs) {
    let id = AppCommandId::new("export_board_glb").expect("a catalog id");
    let document = format!("document={}", board.display());
    let path = format!("path={}", file.display());
    let args = CommandArgs::parse_operands(&id, &[document.as_str(), path.as_str()])
        .expect("operands parse");
    (id, args)
}

/// Why `outcome` was refused, in English.
fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// In a probe child: the headless export of `project` is refused with a
/// reason holding each of `named`, and writes no file.
fn headless_refuses(project: GlbProject, named: &[&str]) {
    let GlbProject {
        root: _root,
        dir,
        app,
        board,
    } = project;
    let mut app = into_headless_run(app);
    let file = dir.join("board.glb");
    let (id, args) = export_args(&board, &file);
    let (outcome, task) = app.dispatch_command_headless(&id, args);
    settle(&mut app, task);
    let reason = refusal(outcome);
    for name in named {
        assert!(reason.contains(name), "{name} is not named: {reason}");
    }
    assert!(!file.exists(), "nothing written");
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    match name {
        #[cfg(unix)]
        "glb_linked_child_sheet" => {
            headless_refuses(linked_child(), &[CHILD, super::confine::OUTSIDE]);
        }
        "glb_escaping_child_reference" => {
            headless_refuses(escaping_child(), &[ROOT, ESCAPING, "outside its folder"]);
        }
        _ => return false,
    }
    true
}

#[cfg(unix)]
#[test]
fn a_headless_export_refuses_a_child_sheet_linked_out_of_the_project() {
    run_here("glb_linked_child_sheet");
}

/// The window reads the linked sheet, so the headless refusal is the
/// folder's rule and not an unreadable fixture.
#[cfg(unix)]
#[test]
fn a_persons_export_reads_a_child_sheet_linked_out_of_the_project() {
    let GlbProject {
        root: _root,
        dir,
        mut app,
        board,
    } = linked_child();
    crate::app::handlers::menu::export::tests::bind_projects(&mut app);
    let file = dir.join("board.glb");
    let (id, args) = export_args(&board, &file);
    let (outcome, task) = app.run_headless_command_in_test(&id, args);
    settle(&mut app, task);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(file.exists(), "the file was written");
}

#[test]
fn a_headless_export_refuses_a_child_reference_out_of_its_parents_folder() {
    run_here("glb_escaping_child_reference");
}
