//! #3646: an Export Job with board outputs (Gerber, NC drill, test points,
//! IPC-2581, ODB++, pick and place) and a BOM, run by the app's own command
//! and by `signex-batch outjob`, writes the same files byte for byte and
//! gives the same summary, DRC in Validate included. A DRC error stops both
//! runs at Validate with nothing written.
//!
//! The app side has the project's board open as a tab, as a person with the
//! project open has: the job refuses a board that is not open, and the BOM's
//! board exclusions read the open board. The batch side reads the saved file.
//! A rule that measures part bodies (#3663) is compared over `board_models`:
//! the app reads the 3D model from the library it has mounted, the batch
//! from the library the project declares, and both find the same parts too
//! tall and stop the same way.

use std::path::PathBuf;

use signex_batch::{ExitStatus, ProjectFiles};
use signex_i18n::RenderTranslatable;

use super::Fixture;
use super::outjob::{app_runs, assert_same_job, batch_runs};
use crate::app::command::CommandOutcome;

/// The Export Job over the `board` fixture: the six board kinds and the BOM,
/// Validate on (ERC and DRC), group folders, a release folder and a zip.
const BOARD_JOB: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/outjob/board.snxout"
));

/// The Export Job whose Validate stops on errors, run over a board with a DRC
/// error.
const DRC_STOP_JOB: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/outjob/drc_stop.snxout"
));

/// The Export Job of a Gerber whose Validate stops on errors, run over
/// `board_models`, whose part is taller than its project's rule allows.
const BODY_JOB: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/outjob/board_models.snxout"
));

/// The DRC finding lines the app's check of the open `board_models` board
/// gives, reading the parts' models from its mounted libraries, as Validate
/// words them (`DRC: <message>`, errors and warnings).
fn app_drc_lines() -> Vec<String> {
    let app = super::gui::open(Fixture::BoardModels);
    let board = PathBuf::from(Fixture::DIR).join("board.snxpcb");
    let project = app.document_state.board_project(&board, None);
    let job = app.drc_check_job_with(&board, project, app.session_library_roots());
    let report = job().expect("the app's DRC runs");
    report
        .findings
        .iter()
        .filter(|f| f.severity != signex_types::check::Severity::Info)
        .map(|f| format!("DRC: {}", f.message))
        .collect()
}

/// The 3D model in the declared library makes C1 6 mm tall, over the
/// project's 5 mm rule: the app finds it, every DRC line the app gives is a
/// line of the batch's stopped run, and both stop at Validate with the same
/// summary (the same error and warning counts), writing nothing.
#[test]
fn a_body_rule_measures_the_library_model_and_stops_the_same_in_the_app_and_the_batch() {
    let lines = app_drc_lines();
    let tall = "DRC: C1 is 6 mm tall, needs at most 5 mm";
    assert!(lines.iter().any(|line| line == tall), "{lines:?}");

    let project = tempfile::tempdir().expect("a project folder");
    let root = project.path();
    let from_app = match app_runs(Fixture::BoardModels, BODY_JOB, root) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("the app did not stop the run: {other:?}"),
    };
    let (outcome, files) = batch_runs(Fixture::BoardModels, BODY_JOB);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    for line in &lines {
        assert!(
            outcome.stderr.contains(line),
            "{line} not in {:?}",
            outcome.stderr
        );
    }
    let stopped = (outcome.stderr.iter())
        .find(|line| line.starts_with("stopped at validate: "))
        .unwrap_or_else(|| panic!("no stop line in {:?}", outcome.stderr));
    assert!(stopped.contains("DRC"), "{stopped}");
    assert!(
        from_app.contains(stopped.as_str()),
        "{stopped} is not in {from_app}"
    );
    assert!(
        !outcome
            .stderr
            .iter()
            .any(|line| line.contains("could not be read")),
        "{:?}",
        outcome.stderr
    );
    let out = PathBuf::from(Fixture::DIR).join("out");
    assert!(!files.has_entry(&out), "the batch made a folder");
}

#[test]
fn board_outputs_and_the_bom_are_the_same_files_and_summary_in_the_app_and_the_batch() {
    let files = assert_same_job(
        Fixture::Board,
        BOARD_JOB,
        &[".gbr", ".drl", ".ipc", ".xml", ".tar", ".csv", ".zip"],
    );

    // R1 is a mechanical part on the board, so neither side lists it (the
    // app read the open board, the batch the saved file); C1 stays.
    let bom = files
        .iter()
        .filter(|(name, _)| name.ends_with(".csv"))
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .find(|text| text.contains("Qty"))
        .expect("the BOM csv");
    assert!(bom.contains("100n"), "{bom}");
    assert!(!bom.contains("10k"), "{bom}");
}

#[test]
fn a_drc_error_stops_the_run_at_validate_and_writes_nothing_in_the_app_and_the_batch() {
    let project = tempfile::tempdir().expect("a project folder");
    let root = project.path();

    let from_app = match app_runs(Fixture::BoardCrowded, DRC_STOP_JOB, root) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("the app did not stop the run: {other:?}"),
    };
    let (outcome, files) = batch_runs(Fixture::BoardCrowded, DRC_STOP_JOB);

    assert!(from_app.contains("stopped at validate"), "{from_app}");
    assert!(!root.join("out").exists(), "the app wrote a folder");
    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = outcome.stderr.join("\n");
    assert!(said.contains("stopped at validate"), "{said}");
    assert!(outcome.stdout.is_empty(), "no report for a stopped run");
    let out = PathBuf::from(Fixture::DIR).join("out");
    assert!(!files.has_entry(&out), "the batch made a folder");
    assert!(files.tree(&out.to_string_lossy()).is_empty());
}
