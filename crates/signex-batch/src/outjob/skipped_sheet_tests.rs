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
