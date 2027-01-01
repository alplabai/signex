//! #3636: an Export Job run by the app's own command (`run_output_job`, the
//! headless path a CLI or an agent takes) and by `signex-batch outjob` writes
//! the same files, byte for byte (the PDF, the PNG pages, the BOM, the
//! netlist and the zip), and gives the same summary. A job that Validate stops
//! writes nothing on both sides.
//!
//! The app side runs over a real temporary copy of the project, because a run
//! writes to disk; the batch side runs over the same files in memory. Both
//! clocks read noon on [`DAY`]. The summary is compared as JSON, with `job`
//! and `folder` cut down to their path below the project folder (the two
//! sides hold the project in different folders); nothing else is changed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_batch::{Command, ExitStatus, Outcome, OutjobArgs, OutjobFormat, ProjectFiles, run};
use signex_i18n::RenderTranslatable;

use super::cli::MemFiles;
use super::{Fixture, gui};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::keymap::AppCommandId;

/// The Export Job over the flat fixture: PDF, PNG, BOM and netlist, Validate
/// on, group folders, a release folder and a zip.
const RELEASE_JOB: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/outjob/release.snxout"
));

/// The Export Job over the `erc_error` fixture: Validate stops on errors.
const STOP_JOB: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/outjob/stop.snxout"
));

/// The job's file name on both sides.
const JOB_FILE: &str = "job.snxout";

/// The app's `run_output_job` over a real copy of `fixture` in `root` with
/// `job` beside the project, as a headless command: its outcome.
pub(super) fn app_runs(fixture: Fixture, job: &[u8], root: &Path) -> CommandOutcome {
    for (name, bytes) in fixture.files() {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("a project folder");
        }
        std::fs::write(path, bytes).expect("a project file");
    }
    let job_path = root.join(JOB_FILE);
    std::fs::write(&job_path, job).expect("the job file");
    let mut app = gui::open_at(fixture, root);
    app.configure_ports(crate::configure::native::native_ports())
        .expect("every required port");
    let project = app.document_state.projects[0].id;
    let bind = app.bind_project_root(project, root);
    settle(&mut app, bind);
    let command = AppCommandId::new("run_output_job").expect("a command id");
    let operand = format!("path={}", job_path.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(&mut app, task);
    outcome
}

/// `signex_batch::run` of `outjob` over `fixture` and `job` in memory.
pub(super) fn batch_runs(fixture: Fixture, job: &[u8]) -> (Outcome, MemFiles) {
    let files = MemFiles::of(fixture);
    let job_path = PathBuf::from(Fixture::DIR).join(JOB_FILE);
    files.put(&job_path.to_string_lossy(), job);
    let command = Command::Outjob(OutjobArgs {
        project: fixture.project_path(),
        job: job_path,
        out: None,
        format: OutjobFormat::Json,
    });
    let outcome = run(&command, &files);
    (outcome, files)
}

/// Every file under `folder`, by its path below it with `/`.
pub(super) fn tree_on_disk(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![(folder.to_path_buf(), Vec::<String>::new())];
    while let Some((dir, names)) = folders.pop() {
        for entry in std::fs::read_dir(&dir).expect("the folder reads") {
            let entry = entry.expect("an entry");
            let mut below = names.clone();
            below.push(entry.file_name().to_string_lossy().into_owned());
            match entry.path().is_dir() {
                true => folders.push((entry.path(), below)),
                false => {
                    let bytes = std::fs::read(entry.path()).expect("a file reads");
                    found.insert(below.join("/"), bytes);
                }
            }
        }
    }
    found
}

/// `shown`, a path of the report, as its path below `project` with `/`.
fn below(project: &Path, shown: &Value) -> Value {
    let path = Path::new(shown.as_str().expect("a path is text"));
    let canonical = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
    let rest = path
        .strip_prefix(project)
        .or_else(|_| path.strip_prefix(&canonical))
        .unwrap_or_else(|_| panic!("{} is not below {}", path.display(), project.display()));
    let names: Vec<String> = rest
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Value::String(names.join("/"))
}

/// The report with `job` and `folder` cut down to their path below `project`.
fn normalised(mut report: Value, project: &Path) -> Value {
    for key in ["job", "folder"] {
        let cut = below(project, &report[key]);
        report[key] = cut;
    }
    report
}

/// The offset of the first byte two files differ at; a file that is a prefix
/// of the other differs where it ends.
fn first_difference(left: &[u8], right: &[u8]) -> Option<usize> {
    left.iter()
        .zip(right)
        .position(|(a, b)| a != b)
        .or((left.len() != right.len()).then_some(left.len().min(right.len())))
}

#[test]
fn a_job_run_writes_the_same_files_and_the_same_report_in_the_app_and_the_batch() {
    let _ = assert_same_run(Fixture::Flat);
}

/// A job's PDF and PNG draw a placed image whose file is there, as the Export
/// dialog does (#3650): the two sides write the same bytes, and the picture
/// changes the pages against the same project with no image.
#[test]
fn a_placed_image_is_drawn_in_the_job_pdf_and_png_on_both_sides() {
    let drawn = assert_same_run(Fixture::JobImage);
    let plain = assert_same_run(Fixture::Flat);
    for kind in [".pdf", ".png"] {
        let page = |tree: &BTreeMap<String, Vec<u8>>| {
            tree.iter()
                .find(|(name, _)| name.ends_with(kind))
                .map(|(_, bytes)| bytes.clone())
                .expect("a page file")
        };
        assert_ne!(page(&drawn), page(&plain), "the {kind} shows no image");
    }
}

/// A placed image whose file is not there is said, in one text on both sides,
/// and the job still writes its files (#3650).
#[test]
fn a_missing_placed_image_is_said_the_same_and_the_job_still_writes_on_both_sides() {
    let project = tempfile::tempdir().expect("a project folder");
    let root = project.path();
    let answered = match app_runs(Fixture::JobImageMissing, RELEASE_JOB, root) {
        CommandOutcome::Answered(report) => report,
        other => panic!("the app did not answer with a report: {other:?}"),
    };
    assert_same_run(Fixture::JobImageMissing);

    let said = answered.to_string();
    for output in ["Schematic PDF", "Schematic PNG"] {
        let line = format!(
            "{output}: PDF export: assets/images/logo.svg was not embedded (the file could \
             not be read (the file is not there)); its image prints as an empty box."
        );
        assert!(said.contains(&line), "{line} is not in {said}");
    }
}

/// A job's PDF and PNG print the port cross references of the sheet numbering,
/// as the Export dialog does (#3650): the same bytes on both sides.
#[test]
fn the_port_cross_references_are_printed_in_the_job_pdf_and_png_on_both_sides() {
    assert_same_job(Fixture::JobPorts, PAGES_JOB, &[".pdf", ".png"]);
}

/// A job of the PDF and the PNG only, with no profile and so no Validate.
const PAGES_JOB: &[u8] = b"format = \"snxout/1\"\nfolder = \"out\"\n\n\
    [[outputs]]\nname = \"Schematic PDF\"\nkind = \"schematic_pdf\"\n\n\
    [[outputs]]\nname = \"Schematic PNG\"\nkind = \"schematic_png\"\ndpi = 36\n";

/// The release job over `fixture` run by the app and by the batch: the same
/// files and the same summary. The files of the batch.
fn assert_same_run(fixture: Fixture) -> BTreeMap<String, Vec<u8>> {
    assert_same_job(
        fixture,
        RELEASE_JOB,
        &[".pdf", ".png", ".csv", ".NET", ".zip"],
    )
}

/// `job` over `fixture` run by the app and by the batch: the same files, one
/// of each of `kinds`, and the same summary. The files of the batch.
pub(super) fn assert_same_job(
    fixture: Fixture,
    job: &[u8],
    kinds: &[&str],
) -> BTreeMap<String, Vec<u8>> {
    let project = tempfile::tempdir().expect("a project folder");
    let root = project.path();

    let answered = match app_runs(fixture, job, root) {
        CommandOutcome::Answered(report) => report,
        other => panic!("the app did not answer with a report: {other:?}"),
    };
    let from_app = tree_on_disk(&root.join("out"));
    let (outcome, files) = batch_runs(fixture, job);
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let from_batch = files.tree(&format!("{}/out", Fixture::DIR));

    let names = |tree: &BTreeMap<String, Vec<u8>>| tree.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&from_app), names(&from_batch), "the same files");
    for kind in kinds {
        assert!(
            from_app.keys().any(|name| name.ends_with(kind)),
            "no {kind} file in {:?}",
            names(&from_app)
        );
    }
    // Every file is compared before failing, so one run names each file that
    // differs and its first differing byte (a zip differs whenever a file in
    // it does).
    let mut differing = Vec::new();
    for (name, bytes) in &from_app {
        assert!(!bytes.is_empty(), "{name} is empty");
        if let Some(at) = first_difference(bytes, &from_batch[name]) {
            differing.push(format!("{name} at byte {at}"));
        }
    }
    assert!(differing.is_empty(), "files that differ: {differing:?}");

    let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
    assert_eq!(
        normalised(answered, root),
        normalised(report, Path::new(Fixture::DIR)),
        "the same summary"
    );
    from_batch
}

#[test]
fn a_validate_stop_writes_nothing_in_the_app_and_the_batch() {
    let project = tempfile::tempdir().expect("a project folder");
    let root = project.path();

    let from_app = match app_runs(Fixture::ErcError, STOP_JOB, root) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("the app did not stop the run: {other:?}"),
    };
    let (outcome, files) = batch_runs(Fixture::ErcError, STOP_JOB);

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
