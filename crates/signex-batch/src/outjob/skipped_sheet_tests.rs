//! #3887: a sheet the walk did not read is what Validate's ERC could not
//! check, so it fails the ERC as an error and the run stops at Validate.

use super::*;
use crate::testing::missing_child_project;

#[test]
fn a_child_sheet_that_is_not_there_fails_the_erc_and_stops_at_validate() {
    let text = job_text(
        "",
        &[PDF],
        Some(("\"Doc\"", "validate = true\non_errors = \"stop\"\n")),
    );
    let files = missing_child_project().with(JOB, text);

    let outcome = run_one_part(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(
        outcome
            .stderr
            .iter()
            .any(|line| line.starts_with("ERC: sheet ")
                && line.ends_with("gone.snxsch was not found")),
        "{said}"
    );
    assert!(said.contains("stopped at validate"), "{said}");
    assert!(said.contains("ERC found"), "{said}");
    assert!(outcome.stdout.is_empty());
    nothing_written(&files);
}

/// A sheet that waits for symbol bodies was read, so it is not a sheet the
/// ERC skipped: it stays a run note and does not fail Validate, as the app's
/// ERC report has no line for it.
#[test]
fn a_sheet_waiting_for_symbol_bodies_does_not_fail_the_erc() {
    let files = one_part_project(Some(only_part_without_value(Severity::Off)));
    let (project, mut set) =
        crate::project::read_project(&files, std::path::Path::new("/work/p/p.snxprj"))
            .expect("the project reads");
    set.bodies_pending
        .push(PathBuf::from("/work/p/root.snxsch"));
    let mut notes = Vec::new();

    let outcome = crate::outjob::validate::run(&files, &project, &set, None, (0, 0), &mut notes);

    assert!(!outcome.failing.contains(&"erc"), "{outcome:?}");
    assert_eq!(outcome.errors, 0, "{outcome:?}");
    assert!(
        outcome
            .lines
            .iter()
            .all(|line| !line.contains("waits for symbol bodies")),
        "{outcome:?}"
    );
}

/// #3920: two sheet files the project cannot tell apart fail Validate's ERC,
/// with the line the app's Validate says. The fold is set here so the test
/// does not depend on the host's file system.
#[test]
fn two_sheet_files_the_project_cannot_tell_apart_fail_the_erc() {
    let files = one_part_project(Some(only_part_without_value(Severity::Off)));
    let (mut project, mut set) =
        crate::project::read_project(&files, std::path::Path::new("/work/p/p.snxprj"))
            .expect("the project reads");
    project.fold = signex_types::path_key::CaseFold::FOLD;
    let root = set.assembled.sheets[&PathBuf::from("/work/p/root.snxsch")].clone();
    set.assembled
        .sheets
        .insert(PathBuf::from("/work/p/ROOT.snxsch"), root);
    let mut notes = Vec::new();

    let outcome = crate::outjob::validate::run(&files, &project, &set, None, (0, 0), &mut notes);

    assert!(outcome.failing.contains(&"erc"), "{outcome:?}");
    assert!(
        outcome
            .lines
            .iter()
            .any(|line| line.contains("are indistinguishable to this project")),
        "{outcome:?}"
    );
}
