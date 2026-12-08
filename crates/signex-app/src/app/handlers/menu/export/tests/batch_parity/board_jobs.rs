//! #3646: an Export Job with board outputs (Gerber, NC drill, test points,
//! IPC-2581, ODB++, pick and place) and a BOM, run by the app's own command
//! and by `signex-batch outjob`, writes the same files byte for byte and
//! gives the same summary, DRC in Validate included. A DRC error stops both
//! runs at Validate with nothing written.
//!
//! The app side has the project's board open as a tab, as a person with the
//! project open has: the job refuses a board that is not open, and the BOM's
//! board exclusions read the open board. The batch side reads the saved file.
//! A rule that measures part bodies is not compared: the CLI refuses it (no
//! library bodies), see `signex-batch` `outjob/board_tests.rs`.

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
