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

fn error(message: &str, sheet: &str) -> Finding {
    Finding {
        rule: "builtin::rule".to_string(),
        severity: Severity::Error,
        message: message.to_string(),
        evidence: json!({}),
        items: Vec::new(),
        sheet: sheet.to_string(),
        key: "k".to_string(),
    }
}

/// The worst case (#3921): 60 unread sheets (ERC warnings whose run notes
/// say `Export Job:`) and 60 items DRC could not check (run notes in the
/// same words). The ERC and DRC findings are still printed.
#[test]
fn sixty_drc_notes_leave_the_finding_on_standard_error() {
    let unread = |n: usize| format!("ERC: sheet /p/s{n}.snxsch was not found");
    let sheets: Vec<String> = (0..60).map(unread).collect();
    let mut notes: Vec<String> = (0..60)
        .map(|n| format!("Export Job: sheet /p/s{n}.snxsch was not found"))
        .collect();
    let items: Vec<String> = (0..60)
        .map(|n| format!("DRC: track {n} could not be checked: not finite"))
        .collect();
    notes.extend(items.iter().cloned());
    let erc = CheckReport::new(
        "erc",
        vec![error("pin 1 of U1 is not connected", "/p/root.snxsch")],
        Vec::new(),
        Vec::new(),
        sheets,
    );
    let drc = CheckReport::new(
        "drc",
        vec![error(
            "clearance 0.1 mm, needs 0.2 mm, GND / VCC",
            "/p/board.snxpcb",
        )],
        Vec::new(),
        Vec::new(),
        items,
    );
    let mut outcome = ValidateOutcome::default();
    outcome.add("erc", "ERC", erc);
    outcome.add("drc", "DRC", drc);
    outcome.finish();

    let said = unsaid_lines(&outcome.lines, &notes);

    let mut want: Vec<String> = (0..25).map(unread).collect();
    want.extend(
        [
            "ERC: 35 check warning(s) not listed, 35 of them errors",
            "ERC: pin 1 of U1 is not connected",
            "DRC: 60 check warning(s) not listed, 60 of them errors",
            "DRC: clearance 0.1 mm, needs 0.2 mm, GND / VCC",
        ]
        .map(str::to_string),
    );
    assert_eq!(said, want);
}
