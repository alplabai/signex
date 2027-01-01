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

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use signex_batch::{ExitStatus, ProjectFiles};
use signex_i18n::RenderTranslatable;

use super::Fixture;
use super::outjob::{app_runs, assert_same_job, batch_runs, tree_on_disk};
use crate::app::command::CommandOutcome;

/// The `board` project file, which stores no rules.
const BOARD_PROJECT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/board/board.snxprj"
));

/// The project file's last key; the rules section goes after it.
const LAST: &str = "  \"enable_git\": false\n}";

/// A rules section with no DRC rule: the check applies the built-in rules,
/// stated as the project's own on both sides.
const RULES: &str = "  \"enable_git\": false,\n  \"rules\": {\n    \"schema\": 1\n  }\n}";

/// The `board` project with an empty rules section stored (`BoardRules`).
pub(super) fn rules_project() -> &'static [u8] {
    static FILE: OnceLock<Vec<u8>> = OnceLock::new();
    FILE.get_or_init(|| {
        let text = String::from_utf8(BOARD_PROJECT.to_vec()).expect("the project is UTF-8");
        assert!(text.contains(LAST), "the board project changed");
        text.replacen(LAST, RULES, 1).into_bytes()
    })
}

/// The rules source the Gerber job file of `tree` states (#4259).
fn stated_rules(tree: &BTreeMap<String, Vec<u8>>) -> String {
    let (name, bytes) = tree
        .iter()
        .find(|(name, _)| name.ends_with("-gerber-job.gbrjob"))
        .expect("a Gerber job file");
    let job: serde_json::Value = serde_json::from_slice(bytes).expect("the job file is JSON");
    job["DesignRuleCheck"]["Rules"]
        .as_str()
        .unwrap_or_else(|| panic!("{name} states no rules source: {job}"))
        .to_string()
}

/// The rules source each job file of `tree` states, one entry per source
/// (#4259: every board output writes its own job file, and each says it).
fn rules_of_every_job_file(tree: &BTreeMap<String, Vec<u8>>) -> BTreeSet<String> {
    let jobs: Vec<_> = tree
        .iter()
        .filter(|(name, _)| name.ends_with(".gbrjob"))
        .collect();
    assert!(
        jobs.len() > 1,
        "the board kinds write their job files: {jobs:?}"
    );
    jobs.into_iter()
        .map(|(name, bytes)| {
            let job: serde_json::Value =
                serde_json::from_slice(bytes).expect("the job file is JSON");
            job["DesignRuleCheck"]["Rules"]
                .as_str()
                .unwrap_or_else(|| panic!("{name} states no rules source: {job}"))
                .to_string()
        })
        .collect()
}

/// A job file's JSON with its stated rules source taken out, the one field
/// the two sides write differently on purpose.
fn job_without_rules(bytes: &[u8]) -> serde_json::Value {
    let mut job: serde_json::Value = serde_json::from_slice(bytes).expect("the job file is JSON");
    let check = job["DesignRuleCheck"]
        .as_object_mut()
        .expect("the job file has a DesignRuleCheck");
    assert!(
        check.remove("Rules").is_some(),
        "no rules source: {check:?}"
    );
    job
}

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

/// The project stores rules, so both sides state the same source (#4259)
/// and every file, the zip too, is the same bytes.
#[test]
fn board_outputs_and_the_bom_are_the_same_files_and_summary_in_the_app_and_the_batch() {
    let files = assert_same_job(
        Fixture::BoardRules,
        BOARD_JOB,
        &[".gbr", ".drl", ".ipc", ".xml", ".tar", ".csv", ".zip"],
    );
    assert_eq!(stated_rules(&files), "Project");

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

/// #4259, `docs/FABRICATION_OUTPUTS.md`: with a project that stores no
/// rules the app checks against this machine's rule profile and the batch,
/// a headless run, against the built-in rules, and each job file says which.
/// The one place the two sides' board job files differ on purpose.
#[test]
fn with_no_stored_rules_the_app_states_its_profile_and_the_batch_the_built_in_rules() {
    let project = tempfile::tempdir().expect("a project folder");
    let root = project.path();
    match app_runs(Fixture::Board, BOARD_JOB, root) {
        CommandOutcome::Answered(_) => {}
        other => panic!("the app did not answer with a report: {other:?}"),
    }
    let from_app = tree_on_disk(&root.join("out"));
    let (outcome, files) = batch_runs(Fixture::Board, BOARD_JOB);
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let from_batch = files.tree(&format!("{}/out", Fixture::DIR));

    assert_eq!(stated_rules(&from_app), "MachineProfile");
    assert_eq!(stated_rules(&from_batch), "BuiltIn");
    let only = |source: &str| BTreeSet::from([source.to_owned()]);
    assert_eq!(rules_of_every_job_file(&from_app), only("MachineProfile"));
    assert_eq!(rules_of_every_job_file(&from_batch), only("BuiltIn"));

    // #4536 review: every other file is the same bytes. Each board kind's
    // job file states the rules, so the job files are compared with that
    // field taken out; the zip holds the job files, so it differs with them
    // and is left out.
    let names = |tree: &BTreeMap<String, Vec<u8>>| tree.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&from_app), names(&from_batch), "the same files");
    for name in from_app.keys().filter(|name| name.ends_with(".gbrjob")) {
        assert_eq!(
            job_without_rules(&from_app[name]),
            job_without_rules(&from_batch[name]),
            "{name} differs past its rules source"
        );
    }
    let differs_on_purpose = |name: &str| name.ends_with(".gbrjob") || name.ends_with(".zip");
    let compared: Vec<&String> = (from_app.keys())
        .filter(|name| !differs_on_purpose(name))
        .collect();
    assert!(
        compared.iter().any(|name| name.ends_with(".gbr")),
        "{compared:?}"
    );
    let differing: Vec<&&String> = (compared.iter())
        .filter(|name| from_app[name.as_str()] != from_batch[name.as_str()])
        .collect();
    assert!(differing.is_empty(), "files that differ: {differing:?}");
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
