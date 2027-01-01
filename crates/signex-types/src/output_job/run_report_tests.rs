//! What Validate found and the JSON a run answers with.

use serde_json::{Value, json};

use super::*;
use crate::check::Finding;

fn finding(severity: Severity, message: &str, key: &str) -> Finding {
    Finding {
        rule: "builtin::rule".to_string(),
        severity,
        message: message.to_string(),
        evidence: json!({}),
        items: Vec::new(),
        sheet: "main".to_string(),
        key: key.to_string(),
    }
}

fn report(check: &str, findings: Vec<Finding>) -> CheckReport {
    CheckReport::new(check, findings, Vec::new(), Vec::new(), Vec::new())
}

#[test]
fn a_report_adds_a_line_a_finding_and_leaves_info_out() {
    let mut outcome = ValidateOutcome::default();
    outcome.add(
        "erc",
        "ERC",
        report(
            "erc",
            vec![
                finding(Severity::Error, "pin open", "a"),
                finding(Severity::Warning, "label alone", "b"),
                finding(Severity::Info, "note", "c"),
            ],
        ),
    );
    assert_eq!(outcome.errors, 1);
    assert_eq!(outcome.warnings, 1);
    assert_eq!(outcome.failing, vec!["erc"]);
    assert_eq!(outcome.lines.len(), 2);
    assert!(outcome.lines.iter().all(|line| line.starts_with("ERC: ")));
}

#[test]
fn a_report_with_only_warnings_is_not_failing() {
    let mut outcome = ValidateOutcome::default();
    outcome.add(
        "drc",
        "DRC",
        report("drc", vec![finding(Severity::Warning, "close", "a")]),
    );
    assert_eq!((outcome.errors, outcome.warnings), (0, 1));
    assert!(outcome.failing.is_empty());
}

/// #3887: what a check could not do (a sheet it did not read) fails it,
/// one error and one line a warning, alongside a not-loaded finding that
/// is only a warning.
#[test]
fn a_report_warning_is_an_error_and_fails_its_check() {
    let mut outcome = ValidateOutcome::default();
    let report = CheckReport::new(
        "erc",
        vec![finding(Severity::Warning, "sheet pin not loaded", "a")],
        Vec::new(),
        Vec::new(),
        vec![
            "ERC: sheet /p/child.snxsch is not read: outside the folder".to_string(),
            "the rule set could not be read".to_string(),
        ],
    );
    outcome.add("erc", "ERC", report);
    assert_eq!(outcome.failing, vec!["erc"]);
    assert_eq!((outcome.errors, outcome.warnings), (2, 1));
    assert_eq!(
        outcome.lines,
        vec![
            "ERC: sheet /p/child.snxsch is not read: outside the folder",
            "ERC: the rule set could not be read",
            "ERC: sheet pin not loaded",
        ]
    );
    assert_eq!(outcome.summary(), "ERC found 2 error(s) and 1 warning(s)");
}

/// #3919: a warning about the rules chosen (in `cautions`) is listed and
/// counted as a warning; the job does not fail on it. An equal entry that
/// is not a caution still fails.
#[test]
fn a_caution_is_a_listed_warning_not_an_error() {
    let lowered = "DRC rule 'tight' lowers net class 'Hv' clearance 0.6 → 0.2 mm";
    let warnings = |n: usize| vec![lowered.to_string(); n];
    let only_caution = CheckReport::new("drc", Vec::new(), Vec::new(), Vec::new(), warnings(1))
        .with_cautions(warnings(1));
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", only_caution);
    assert_eq!((outcome.errors, outcome.warnings), (0, 1));
    assert!(outcome.failing.is_empty(), "{outcome:?}");
    // A DRC note already starts with `DRC`, so its line is not prefixed
    // again, as for every other check warning.
    assert_eq!(outcome.lines, [lowered]);

    let twice = CheckReport::new("drc", Vec::new(), Vec::new(), Vec::new(), warnings(2))
        .with_cautions(warnings(1));
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", twice);
    assert_eq!((outcome.errors, outcome.warnings), (1, 1));
    assert_eq!(outcome.failing, vec!["drc"]);
}

/// #3921: the "not listed" line says how many of the cut warnings fail the
/// check, so cutting never hides an error; the counts are unchanged.
#[test]
fn the_not_listed_line_counts_the_errors_it_cuts() {
    let lowered =
        |n: usize| format!("DRC rule 'r{n}' lowers net class 'Hv' clearance 0.6 → 0.2 mm");
    let cautions: Vec<String> = (0..26).map(lowered).collect();
    let mut warnings = cautions.clone();
    warnings.push("DRC rules: 1 written rule(s) not applied".to_string());
    warnings.push("DRC: track 1 could not be checked: not finite".to_string());
    let report = CheckReport::new("drc", Vec::new(), Vec::new(), Vec::new(), warnings)
        .with_cautions(cautions);
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", report);
    assert_eq!((outcome.errors, outcome.warnings), (2, 26));
    assert_eq!(outcome.failing, vec!["drc"]);
    assert_eq!(outcome.lines.len(), MAX_WARNING_LINES + 1);
    assert_eq!(
        outcome.lines.last().map(String::as_str),
        Some("DRC: 3 check warning(s) not listed, 2 of them errors")
    );
}

/// #3921, the worst case: an ERC with 60 unread sheets and a DRC with 60
/// items it could not check share 25 warning lines and one "not listed"
/// line each, so every finding and the BOM line stay in the log; every
/// warning still counts.
#[test]
fn sixty_warnings_leave_the_findings_listed() {
    let report = |check: &str, label: &str, warning: fn(usize) -> String| {
        CheckReport::new(
            check,
            vec![
                finding(Severity::Error, &format!("{label} short"), "a"),
                finding(Severity::Error, &format!("{label} open"), "b"),
                finding(Severity::Warning, &format!("{label} close"), "c"),
            ],
            Vec::new(),
            Vec::new(),
            (0..60).map(warning).collect(),
        )
    };
    let unread = |n: usize| format!("ERC: sheet /p/s{n}.snxsch was not found");
    let skipped = |n: usize| format!("DRC: track {n} could not be checked: not finite");
    let mut outcome = ValidateOutcome::default();
    outcome.add("erc", "ERC", report("erc", "ERC", unread));
    outcome.add("drc", "DRC", report("drc", "DRC", skipped));
    outcome.add_bom(1, 0);
    outcome.finish();

    assert_eq!((outcome.errors, outcome.warnings), (125, 2));
    assert_eq!(outcome.failing, vec!["erc", "drc", "bom"]);
    assert_eq!(outcome.warning_lines, MAX_WARNING_LINES);
    let mut want: Vec<String> = (0..25).map(unread).collect();
    want.extend(
        [
            "ERC: 35 check warning(s) not listed, 35 of them errors",
            "ERC: ERC open",
            "ERC: ERC short",
            "ERC: ERC close",
            "DRC: 60 check warning(s) not listed, 60 of them errors",
            "DRC: DRC open",
            "DRC: DRC short",
            "DRC: DRC close",
            "BOM checks: 1 error(s), 0 warning(s)",
        ]
        .map(str::to_string),
    );
    assert_eq!(outcome.lines, want);
    assert!(outcome.lines.len() <= MAX_VALIDATE_LINES);
}

#[test]
fn a_check_that_could_not_run_is_one_error() {
    let mut outcome = ValidateOutcome::default();
    outcome.add_drc_failure("no board");
    assert_eq!(outcome.errors, 1);
    assert_eq!(outcome.failing, vec!["drc"]);
    assert_eq!(
        outcome.lines,
        vec!["DRC: the check could not run: no board"]
    );
}

#[test]
fn the_bom_counts_add_one_line_only_when_there_are_any() {
    let mut none = ValidateOutcome::default();
    none.add_bom(0, 0);
    assert_eq!(none, ValidateOutcome::default());

    let mut warned = ValidateOutcome::default();
    warned.add_bom(0, 2);
    assert_eq!((warned.errors, warned.warnings), (0, 2));
    assert!(warned.failing.is_empty());
    assert_eq!(warned.lines, vec!["BOM checks: 0 error(s), 2 warning(s)"]);

    let mut failed = ValidateOutcome::default();
    failed.add_bom(3, 1);
    assert_eq!(failed.failing, vec!["bom"]);
    assert_eq!((failed.errors, failed.warnings), (3, 1));
}

#[test]
fn the_log_keeps_at_most_fifty_lines() {
    let mut outcome = ValidateOutcome {
        lines: (0..80).map(|n| n.to_string()).collect(),
        ..ValidateOutcome::default()
    };
    outcome.finish();
    assert_eq!(outcome.lines.len(), MAX_VALIDATE_LINES);
    assert_eq!(outcome.lines[0], "0");
}

#[test]
fn the_summary_names_the_failing_checks() {
    let mut outcome = ValidateOutcome::default();
    assert_eq!(
        outcome.summary(),
        "Validate found 0 error(s) and 0 warning(s)"
    );
    outcome.errors = 3;
    outcome.warnings = 2;
    outcome.failing = vec!["erc", "bom"];
    assert_eq!(
        outcome.summary(),
        "ERC, BOM found 3 error(s) and 2 warning(s)"
    );
    assert_eq!(
        outcome.counts(),
        CheckCounts {
            errors: 3,
            warnings: 2
        }
    );
}

/// The shape the JSON answer of `run_output_job` has: field order and the
/// fields left out when empty.
#[test]
fn a_full_report_serializes_to_its_shape() {
    let report = JobReport {
        job: "fab.snxout".to_string(),
        folder: "out/R1".to_string(),
        variant: "Default".to_string(),
        outputs: vec![WrittenOutput {
            name: "Docs".to_string(),
            files: vec!["Reports/a.pdf".to_string(), "Reports/b.pdf".to_string()],
        }],
        skipped: vec!["Odd".to_string()],
        warnings: vec!["careful".to_string()],
        profile: Some("Release".to_string()),
        checks: Some(CheckCounts {
            errors: 0,
            warnings: 2,
        }),
        zip: Some("R1.zip".to_string()),
        removed: vec!["old.pdf".to_string()],
        skipped_kinds: vec![SkippedOutput {
            name: "Odd".to_string(),
            kind: "hologram".to_string(),
        }],
    };
    let text = serde_json::to_string(&report).unwrap();
    assert_eq!(
        text,
        concat!(
            r#"{"job":"fab.snxout","folder":"out/R1","variant":"Default","#,
            r#""outputs":[{"name":"Docs","files":["Reports/a.pdf","Reports/b.pdf"]}],"#,
            r#""skipped":["Odd"],"warnings":["careful"],"profile":"Release","#,
            r#""checks":{"errors":0,"warnings":2},"zip":"R1.zip","removed":["old.pdf"],"#,
            r#""skipped_kinds":[{"name":"Odd","kind":"hologram"}]}"#
        )
    );
    assert_eq!(report.file_count(), 2);
}

#[test]
fn an_empty_report_leaves_the_optional_fields_out() {
    let text = serde_json::to_string(&JobReport::default()).unwrap();
    assert_eq!(
        text,
        r#"{"job":"","folder":"","variant":"","outputs":[],"skipped":[],"warnings":[]}"#
    );
    let value: Value = serde_json::from_str(&text).unwrap();
    for key in ["profile", "checks", "zip", "removed", "skipped_kinds"] {
        assert!(value.get(key).is_none(), "{key}");
    }
    assert_eq!(JobReport::default().file_count(), 0);
}

/// #4259: the DRC's own counts are kept apart from the totals, which the
/// ERC and the BOM checks add to; a DRC that could not run leaves none, so
/// the files say not checked.
#[test]
fn the_drc_counts_are_kept_apart_from_the_totals() {
    use crate::output_job::{CheckedDrc, CheckedRules, DrcCounts, DrcStatus, RulesSource};
    let rules = CheckedRules::of(RulesSource::Project, &crate::project::DrcRuleSet::default());
    let mut outcome = ValidateOutcome::default();
    assert_eq!(outcome.drc_status(), DrcStatus::NotChecked);
    outcome.add(
        "erc",
        "ERC",
        report("erc", vec![finding(Severity::Error, "pin open", "a")]),
    );
    let drc = CheckReport::new(
        "drc",
        vec![finding(Severity::Warning, "near", "b")],
        Vec::new(),
        Vec::new(),
        vec!["a keepout not checked".to_string()],
    );
    outcome.add_drc(drc, rules.clone());
    outcome.add_bom(2, 0);
    let counts = DrcCounts {
        errors: 0,
        warnings: 1,
        not_checked: 1,
        waived: 0,
    };
    assert_eq!(
        outcome.drc_status(),
        DrcStatus::Checked(CheckedDrc { counts, rules })
    );
    assert_eq!((outcome.errors, outcome.warnings), (4, 1), "the totals");
    assert_eq!(outcome.failing, ["erc", "drc", "bom"]);
    let mut failed = ValidateOutcome::default();
    failed.add_drc_failure("no outline");
    assert_eq!(failed.drc_status(), DrcStatus::NotChecked);
}
