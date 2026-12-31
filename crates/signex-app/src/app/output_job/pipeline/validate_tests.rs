//! The app's Validate over captured checks: 60 warnings a check leave its
//! findings in the log (#3921), and a DRC caution is a listed warning that
//! does not fail the run (#3919).

use serde_json::json;
use signex_types::check::{CheckReport, Finding, Severity};
use signex_types::output_job::{CheckedRules, RulesSource};
use signex_types::project::DrcRuleSet;

use super::ChecksJob;

fn finding(severity: Severity, message: &str) -> Finding {
    Finding {
        rule: "builtin::rule".to_string(),
        severity,
        message: message.to_string(),
        evidence: json!({}),
        items: Vec::new(),
        sheet: "main".to_string(),
        key: message.to_string(),
    }
}

/// The rules a captured DRC applies.
fn rules() -> CheckedRules {
    CheckedRules::of(RulesSource::Project, &DrcRuleSet::default())
}

/// A report of `check` with 60 warnings and one error finding.
fn with_sixty(check: &str, label: &str) -> CheckReport {
    let warnings = (0..60)
        .map(|n| format!("{label}: item {n} could not be checked"))
        .collect();
    let findings = vec![finding(Severity::Error, &format!("{label} short"))];
    CheckReport::new(check, findings, Vec::new(), Vec::new(), warnings)
}

#[test]
fn sixty_warnings_a_check_leave_the_findings_in_the_log() {
    let job = ChecksJob {
        erc: Some(Box::new(|| with_sixty("erc", "ERC"))),
        drc: Some((Box::new(|| Ok(with_sixty("drc", "DRC"))), rules())),
        bom_errors: 0,
        bom_warnings: 0,
    };

    let outcome = job.run();

    assert_eq!(outcome.errors, 122);
    assert_eq!(outcome.failing, vec!["erc", "drc"]);
    for line in ["ERC: ERC short", "DRC: DRC short"] {
        assert!(
            outcome.lines.iter().any(|l| l == line),
            "{line}: {:?}",
            outcome.lines
        );
    }
}

#[test]
fn a_drc_caution_alone_is_a_listed_warning() {
    let lowered = "DRC rule 'tight' lowers net class 'Hv' clearance 0.6 → 0.2 mm".to_string();
    let report = CheckReport::new(
        "drc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![lowered.clone()],
    )
    .with_cautions(vec![lowered.clone()]);
    let job = ChecksJob {
        erc: None,
        drc: Some((Box::new(move || Ok(report)), rules())),
        bom_errors: 0,
        bom_warnings: 0,
    };

    let outcome = job.run();

    assert_eq!((outcome.errors, outcome.warnings), (0, 1));
    assert!(outcome.failing.is_empty(), "{outcome:?}");
    assert_eq!(outcome.lines, [lowered]);
    // #4259: the files of the run state its DRC clean, its warning counted.
    assert_eq!(outcome.drc_status().word(), "Clean");
}
