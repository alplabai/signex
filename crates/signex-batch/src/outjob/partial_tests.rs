//! A write that fails part way: what was written is listed, the folder is said
//! to be left partly written, the exit is 2, and `--format json` carries the
//! report of the written files with `stopped`.

use std::path::Path;

use super::*;

/// The job over the BOM and the netlist: two files, written in turn.
fn two_files() -> MemoryFiles {
    flat_with(&job_text("", &[BOM, NET], None))
}

fn run_as(files: &MemoryFiles, format: OutjobFormat) -> Outcome {
    run(
        &Command::Outjob(OutjobArgs {
            project: PathBuf::from("p/flat.snxprj"),
            job: PathBuf::from("p/job.snxout"),
            out: None,
            format,
        }),
        files,
    )
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .expect("a file name")
        .to_string_lossy()
        .into_owned()
}

#[test]
fn a_failed_second_write_lists_the_first_file_and_the_partly_written_folder_as_text() {
    let files = two_files().failing_write_after(1);

    let outcome = run_as(&files, OutjobFormat::Text);

    let written = files.written();
    assert_eq!(written.len(), 1, "{written:?}");
    let first = name_of(&written[0]);
    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty(), "text prints no report");
    let said = stderr(&outcome);
    assert!(said.contains("cannot write"), "{said}");
    assert!(said.contains("no space left on the device"), "{said}");
    let listed = outcome
        .stderr
        .iter()
        .find(|line| line.starts_with("written before the run stopped (1): "))
        .expect("a written line");
    assert!(listed.ends_with(&first), "{listed} should end in {first}");
    assert!(
        said.contains(&format!(
            "the folder {} is left partly written",
            shown("/work/p/out")
        )),
        "{said}"
    );
}

#[test]
fn a_failed_second_write_is_reported_as_json_with_the_files_written_and_where_it_stopped() {
    let files = two_files().failing_write_after(1);

    let outcome = run_as(&files, OutjobFormat::Json);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
    let first = name_of(&files.written()[0]);
    assert_eq!(report["folder"], shown("/work/p/out"));
    let listed: Vec<&str> = report["outputs"]
        .as_array()
        .expect("outputs")
        .iter()
        .flat_map(|output| output["files"].as_array().expect("files"))
        .map(|file| file.as_str().expect("a file"))
        .collect();
    assert_eq!(listed, vec![first.as_str()]);
    assert_eq!(report["stopped"]["at"], "package");
    let reason = report["stopped"]["reason"].as_str().expect("a reason");
    assert!(reason.starts_with("cannot write"), "{reason}");
    assert!(reason.contains("no space left on the device"), "{reason}");
    assert!(report.get("zip").is_none(), "the zip is written last");
    assert!(stderr(&outcome).contains("left partly written"));
}

#[test]
fn a_failed_zip_write_leaves_every_file_listed() {
    let text = job_text(
        "",
        &[BOM, NET],
        Some(("\"Parts\", \"Nets\"", "validate = false\nzip = true\n")),
    );
    let files = flat_with(&text).failing_write_after(2);

    let outcome = run_as(&files, OutjobFormat::Json);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
    let count: usize = report["outputs"]
        .as_array()
        .expect("outputs")
        .iter()
        .map(|output| output["files"].as_array().expect("files").len())
        .sum();
    assert_eq!(count, 2);
    assert!(
        report["stopped"]["reason"]
            .as_str()
            .expect("a reason")
            .contains(".zip"),
        "{report}"
    );
    assert!(report.get("zip").is_none());
}

#[test]
fn a_first_write_that_fails_is_not_a_partial_write() {
    let files = two_files().failing_write_after(0);

    let outcome = run_as(&files, OutjobFormat::Json);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty(), "no report: nothing was written");
    let said = stderr(&outcome);
    assert!(said.contains("cannot write"), "{said}");
    assert!(!said.contains("partly written"), "{said}");
    assert!(files.written().is_empty());
}
