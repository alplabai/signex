//! #3921: which Validate lines `unsaid_lines` leaves for standard error,
//! and a DRC full of run notes that still prints its findings.

use serde_json::json;
use signex_types::check::{CheckReport, Finding, Severity};
use signex_types::output_job::ValidateOutcome;

use super::unsaid_lines;

fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| text.to_string()).collect()
}

/// Each note stands for one equal line: a line said three times with two
/// equal notes is kept once.
#[test]
fn each_note_drops_one_equal_line() {
    let said = unsaid_lines(
        &owned(&["DRC: a", "DRC: a", "DRC: a"]),
        &owned(&["DRC: a", "DRC: a"]),
    );
    assert_eq!(said, ["DRC: a"]);
}

/// A line no note equals is kept, as an unread sheet's `ERC:` line is
/// beside the run's `Export Job:` note; a note with no line drops nothing.
#[test]
fn a_line_no_note_equals_is_kept() {
    let said = unsaid_lines(
        &owned(&["ERC: sheet /p/gone.snxsch was not found", "DRC: a"]),
        &owned(&[
            "Export Job: sheet /p/gone.snxsch was not found",
            "DRC: a",
            "DRC: b",
        ]),
    );
    assert_eq!(said, ["ERC: sheet /p/gone.snxsch was not found"]);
}

/// 60 items DRC could not check are run notes and Validate warnings; the
/// clearance finding is still printed (#3921).
#[test]
fn sixty_drc_notes_leave_the_finding_on_standard_error() {
    let notes: Vec<String> = (0..60)
        .map(|n| format!("DRC: track {n} could not be checked: not finite"))
        .collect();
    let finding = Finding {
        rule: "builtin::clearance".to_string(),
        severity: Severity::Error,
        message: "clearance 0.1 mm, needs 0.2 mm, GND / VCC".to_string(),
        evidence: json!({}),
        items: Vec::new(),
        sheet: "/p/board.snxpcb".to_string(),
        key: "k".to_string(),
    };
    let report = CheckReport::new("drc", vec![finding], Vec::new(), Vec::new(), notes.clone());
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", report);
    outcome.finish();

    let said = unsaid_lines(&outcome.lines, &notes);

    assert_eq!(
        said,
        [
            "DRC: 40 more check warning(s) not listed",
            "DRC: clearance 0.1 mm, needs 0.2 mm, GND / VCC",
        ]
    );
}
