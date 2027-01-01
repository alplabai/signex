//! #4259: the job file states the design rule check status it was given:
//! not checked by default, else the status, counts, rules source and rules
//! digest. Generate runs no check, and no other file changes with it.

use serde_json::{Value, json};
use signex_types::output_job::{CheckedDrc, CheckedRules, DrcCounts, DrcStatus, RulesSource};

use super::fixture::fixture_board;
use super::{FabExtras, FabOptions, FabSet, file, generate};

fn generated_with(drc: DrcStatus) -> FabSet {
    let options = FabOptions {
        drc,
        ..FabOptions::all("fab")
    };
    generate(&fixture_board(), &FabExtras::default(), &options).expect("generates")
}

fn job_check(set: &FabSet) -> Value {
    let job = file(set, "fab-job.gbrjob").expect("job file");
    let job: Value = serde_json::from_str(job).expect("the job file is JSON");
    job["DesignRuleCheck"].clone()
}

fn failing() -> DrcStatus {
    DrcStatus::Checked(CheckedDrc {
        counts: DrcCounts {
            errors: 2,
            warnings: 1,
            not_checked: 0,
            waived: 1,
        },
        rules: CheckedRules {
            source: RulesSource::Project,
            digest: "0123456789ab".to_owned(),
        },
    })
}

#[test]
fn a_board_with_no_check_given_is_not_checked_in_the_job_file() {
    let set = generated_with(DrcStatus::NotChecked);
    assert_eq!(job_check(&set), json!({ "Status": "NotChecked" }));
    let default = generate(
        &fixture_board(),
        &FabExtras::default(),
        &FabOptions::all("fab"),
    )
    .expect("generates");
    assert_eq!(job_check(&default), json!({ "Status": "NotChecked" }));
}

#[test]
fn a_failing_check_is_stated_with_its_counts_and_rules() {
    let set = generated_with(failing());
    let want = json!({
        "Status": "Failing",
        "Errors": 2,
        "Warnings": 1,
        "NotChecked": 0,
        "Waived": 1,
        "Rules": "Project",
        "RulesDigest": "0123456789ab",
    });
    assert_eq!(job_check(&set), want);
}

#[test]
fn a_clean_check_is_stated_clean() {
    let clean = DrcStatus::Checked(CheckedDrc {
        counts: DrcCounts::default(),
        rules: CheckedRules {
            source: RulesSource::MachineProfile,
            digest: "ba9876543210".to_owned(),
        },
    });
    let check = job_check(&generated_with(clean));
    assert_eq!(check["Status"], "Clean");
    assert_eq!(check["Rules"], "MachineProfile");
    assert_eq!(check["Waived"], 0, "the waived count is always written");
}

/// #4536 review point 1: a check whose only errors are waived is stated
/// clean, with the waived count beside it.
#[test]
fn a_clean_check_with_waived_errors_states_the_waived_count() {
    let waived = DrcStatus::Checked(CheckedDrc {
        counts: DrcCounts {
            waived: 2,
            ..DrcCounts::default()
        },
        rules: CheckedRules {
            source: RulesSource::Project,
            digest: "0123456789ab".to_owned(),
        },
    });
    let check = job_check(&generated_with(waived));
    assert_eq!(check["Status"], "Clean");
    assert_eq!(check["Errors"], 0);
    assert_eq!(check["Waived"], 2);
}

/// The status is in the job file only: every other file is the same bytes.
#[test]
fn the_status_changes_no_other_file() {
    let unchecked = generated_with(DrcStatus::NotChecked);
    let checked = generated_with(failing());
    assert_eq!(unchecked.files.len(), checked.files.len());
    for (a, b) in unchecked.files.iter().zip(&checked.files) {
        assert_eq!(a.name, b.name);
        if a.name != "fab-job.gbrjob" {
            assert!(a.contents == b.contents, "{} changed", a.name);
        }
    }
}
