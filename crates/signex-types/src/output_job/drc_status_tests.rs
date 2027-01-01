//! #4259: the design rule check status a set of fabrication files states.

use serde_json::json;

use super::*;
use crate::check::{Finding, WaivedFinding};

fn finding(severity: Severity, key: &str) -> Finding {
    Finding {
        rule: "builtin::clearance".to_string(),
        severity,
        message: format!("finding {key}"),
        evidence: json!({}),
        items: Vec::new(),
        sheet: "board".to_string(),
        key: key.to_string(),
    }
}

fn report(findings: Vec<Finding>, warnings: &[&str]) -> CheckReport {
    let warnings = warnings.iter().map(|w| w.to_string()).collect();
    CheckReport::new("drc", findings, Vec::new(), Vec::new(), warnings)
}

fn checked(counts: DrcCounts) -> DrcStatus {
    DrcStatus::Checked(CheckedDrc {
        counts,
        rules: CheckedRules::of(RulesSource::Project, &DrcRuleSet::default()),
    })
}

#[test]
fn the_counts_leave_info_out_and_count_skipped_items_apart_from_cautions() {
    let findings = vec![
        finding(Severity::Error, "a"),
        finding(Severity::Warning, "b"),
        finding(Severity::Info, "c"),
    ];
    let report = report(findings, &["a keepout not checked", "a rule lowers a gap"])
        .with_cautions(vec!["a rule lowers a gap".to_string()]);
    let counts = DrcCounts::of(&report);
    assert_eq!(
        counts,
        DrcCounts {
            errors: 1,
            warnings: 2,
            not_checked: 1,
            waived: 0,
        }
    );
    assert!(!counts.is_clean());
}

fn waived(finding: Finding) -> WaivedFinding {
    WaivedFinding {
        finding,
        waiver: json!({ "kind": "finding", "reason": "accepted" }),
    }
}

/// #4536 review point 1: a board whose only error is waived is clean, and
/// the job file says how many findings were waived, so it is told apart
/// from a board with no finding. A waived info finding is not counted.
#[test]
fn waived_findings_are_counted_beside_a_clean_status() {
    let hidden = vec![
        waived(finding(Severity::Error, "short")),
        waived(finding(Severity::Warning, "gap")),
        waived(finding(Severity::Info, "note")),
    ];
    let all_waived = CheckReport::new("drc", Vec::new(), hidden, Vec::new(), Vec::new());
    let counts = DrcCounts::of(&all_waived);
    assert_eq!(counts.errors, 0, "{counts:?}");
    assert_eq!(counts.waived, 2, "{counts:?}");
    let status = checked(counts);
    assert_eq!(status.word(), "Clean");
    assert_eq!(status.job_json()["Waived"], 2);

    let nothing = checked(DrcCounts::of(&report(Vec::new(), &[])));
    assert_eq!(nothing.word(), "Clean");
    assert_eq!(nothing.job_json()["Waived"], 0, "always written");
}

#[test]
fn a_check_is_clean_only_with_no_error_and_every_item_checked() {
    let warnings_only = DrcCounts {
        warnings: 3,
        ..DrcCounts::default()
    };
    assert_eq!(checked(warnings_only).word(), "Clean");
    assert!(checked(warnings_only).is_clean());
    let skipped = DrcCounts {
        not_checked: 1,
        ..DrcCounts::default()
    };
    assert_eq!(checked(skipped).word(), "Failing");
    let errors = DrcCounts {
        errors: 1,
        ..DrcCounts::default()
    };
    assert_eq!(checked(errors).word(), "Failing");
    assert_eq!(DrcStatus::NotChecked.word(), "NotChecked");
    assert!(!DrcStatus::NotChecked.is_clean());
}

#[test]
fn the_digest_is_twelve_hex_digits_and_follows_the_rules() {
    let plain = rules_digest(&DrcRuleSet::default());
    assert_eq!(plain.len(), 12);
    assert!(plain.chars().all(|c| c.is_ascii_hexdigit()), "{plain}");
    assert_eq!(
        plain,
        rules_digest(&DrcRuleSet::default()),
        "one set, one digest"
    );
    assert!(
        DrcRuleSet::default().sha256_hex().starts_with(&plain),
        "the hash check_drc gives"
    );
    let written = DrcRuleSet {
        dsl: Some("rule gap { clearance 0.2mm }".to_string()),
        ..DrcRuleSet::default()
    };
    assert_ne!(plain, rules_digest(&written));
}

#[test]
fn the_job_object_holds_the_counts_and_rules_only_for_a_check_that_ran() {
    assert_eq!(
        DrcStatus::NotChecked.job_json(),
        json!({ "Status": "NotChecked" })
    );
    let status = checked(DrcCounts {
        errors: 2,
        warnings: 1,
        not_checked: 0,
        waived: 3,
    });
    let digest = rules_digest(&DrcRuleSet::default());
    assert_eq!(
        status.job_json(),
        json!({
            "Status": "Failing",
            "Errors": 2,
            "Warnings": 1,
            "NotChecked": 0,
            "Waived": 3,
            "Rules": "Project",
            "RulesDigest": digest,
        })
    );
}
