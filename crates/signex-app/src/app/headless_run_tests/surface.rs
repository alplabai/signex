//! "This run is the CLI" rows: a headless run stamps an unnamed agent's step
//! as the CLI's, says why an export printed cached cell results, and says
//! every admission journal failure; a person at the window does none of it.

use signex_engine::StepOrigin;
use signex_notebook::PACKAGE_IMPORT;

use super::{into_headless_run, run_here};
use crate::app::agent::AgentMsg;
use crate::app::agent::journal::Lane;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::origin::Origin;
use crate::app::handlers::menu::export::tests::{app_workspace, bind_projects};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// What every reason an export did not run its cells starts with
/// (`notebook-cells-export-*`).
const CELLS_NOT_RUN: &str = "Python cells were not run";

/// An agent that names no client, as every request on the wire today.
fn unnamed_agent() -> Origin {
    Origin::agent(Some(4242))
}

/// An app on a project in `dir` whose notebook holds one Python cell (a
/// cell needs a label to be one).
fn notebook_app(dir: &tempfile::TempDir) -> Signex {
    let folder = dir.path().join("notebook");
    std::fs::create_dir_all(&folder).expect("notebook folder");
    let text = format!(
        "{PACKAGE_IMPORT}\n= Ripple\n#python(label: \"ripple\")[```python\nprint(1)\n```]\n"
    );
    std::fs::write(folder.join("design.snxnbk"), text).expect("notebook");
    app_workspace(&dir.path().to_string_lossy(), &[])
}

/// Export the notebook of `app`'s project to `dir`; the Messages lines that
/// say its cells were not run.
fn cells_not_run_lines(app: &mut Signex, dir: &tempfile::TempDir) -> Vec<String> {
    let _ = crate::diagnostics::init_logging();
    bind_projects(app);
    let id = AppCommandId::new("export_notebook_pdf").expect("a catalog id");
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let path = format!("path={}", dir.path().join("out.pdf").display());
    let args = CommandArgs::parse_operands(&id, &[&document, &path]).expect("operands parse");
    let mark = crate::diagnostics::newest_entry_id();
    let outcome = app.run_operands_settled(&id, &args).0;
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .filter(|entry| entry.message.contains(CELLS_NOT_RUN))
        .map(|entry| entry.message)
        .collect()
}

/// The admission journal of one project failed twice in a row: how many
/// times Messages said it.
fn admission_failures_said(app: &mut Signex) -> usize {
    let _ = crate::diagnostics::init_logging();
    let needle = format!("Agent journal: disk full {}", uuid::Uuid::now_v7().simple());
    let before = crate::diagnostics::logged_count(&needle);
    let failure = needle.trim_start_matches("Agent journal: ").to_string();
    for _ in 0..2 {
        let _ = app.update(Message::Agent(AgentMsg::JournalDrained {
            project: std::env::temp_dir().join("journal-project"),
            queue: None,
            owner: None,
            lane: Lane::Admission,
            failures: vec![failure.clone()],
            kept: None,
        }));
    }
    crate::diagnostics::logged_count(&needle) - before
}

/// The headless scenario `name`, run; `false` when it is not one of these.
pub(super) fn run_scenario(name: &str) -> bool {
    match name {
        "cli_step_origin" => {
            let app = into_headless_run(Signex::new().0);
            assert_eq!(app.step_origin_of(&unnamed_agent()), StepOrigin::Cli);
        }
        "cli_notebook_cells" => {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut app = into_headless_run(notebook_app(&dir));
            let said = cells_not_run_lines(&mut app, &dir);
            assert_eq!(said.len(), 1, "{said:?}");
        }
        "cli_admission_journal" => {
            let mut app = into_headless_run(Signex::new().0);
            assert_eq!(admission_failures_said(&mut app), 2, "each one is said");
        }
        _ => return false,
    }
    true
}

#[test]
fn a_headless_run_stamps_an_unnamed_agents_step_as_the_cli() {
    run_here("cli_step_origin");
}

#[test]
fn the_window_stamps_an_unnamed_agents_step_as_the_socket() {
    let (app, _boot) = Signex::new();
    assert_eq!(app.step_origin_of(&unnamed_agent()), StepOrigin::Socket);
}

#[test]
fn a_headless_notebook_export_says_why_its_cells_were_not_run() {
    run_here("cli_notebook_cells");
}

#[test]
fn a_persons_notebook_export_says_nothing_about_running_cells() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = notebook_app(&dir);
    let said = cells_not_run_lines(&mut app, &dir);
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn a_headless_run_says_every_admission_journal_failure() {
    run_here("cli_admission_journal");
}

#[test]
fn the_window_says_an_admission_journal_failure_once_per_project() {
    let (mut app, _boot) = Signex::new();
    assert_eq!(admission_failures_said(&mut app), 1);
}
