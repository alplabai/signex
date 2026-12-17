//! #3984: a headless run fills a board inline. Its answer to an edit is
//! given with the edit's fills installed, and no board job is left in
//! flight for a settle budget to drop. The window runs the same work as a
//! board job (`handlers::pcb_board_job_tests`).

use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::{into_headless_run, run_here};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::poured_board;
use crate::keymap::AppCommandId;

/// A project in `dir` whose board `board.snxpcb`, two pours on it, is open
/// in view.
fn poured_app(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), poured_board());
    (app, path)
}

/// Round the corners of the net-1 pour of the board at `path`, through the
/// headless command path.
fn round_the_pour(app: &mut Signex, path: &Path) -> CommandOutcome {
    let id = AppCommandId::new("set_pour_corners").expect("a catalog id");
    let document = format!("document={}", path.display());
    let ids = format!("ids={}", Uuid::from_u128(0x21));
    let operands = [
        document.as_str(),
        ids.as_str(),
        "corners=rounded",
        "corner_size=0.5",
    ];
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands parse");
    app.dispatch_command_headless(&id, args).0
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    if name != "cli_board_edit_fills_inline" {
        return false;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let (desktop, path) = poured_app(&dir);
    let mut app = into_headless_run(desktop);
    app.ui_state.first_run_tour_open = false;
    assert!(app.interaction_state.pcb_ratsnest.runs_inline());
    let before = app.board_revision(&path);

    let outcome = round_the_pour(&mut app, &path);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(answer["pours"][0]["filled"], true, "{answer}");
    assert!(app.board_revision(&path) > before, "the edit ran");
    let board = app.document_state.pcb_board(&path).expect("the board");
    let full = pcb_geom::zone_fills(board);
    assert_eq!(
        app.current_pour_fills(&path),
        Some(&full),
        "the edit's fills are installed when it answers"
    );
    let ratsnest = &app.interaction_state.pcb_ratsnest;
    assert!(ratsnest.jobs_in_flight().is_empty(), "no job in flight");
    assert_eq!(ratsnest.jobs_started(), 0, "the work ran inline");
    true
}

#[test]
fn a_headless_board_edit_answers_with_its_fills_installed_and_no_job_in_flight() {
    run_here("cli_board_edit_fills_inline");
}
