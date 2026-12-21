//! The findings an edit's copper made (docs/DECISIONS.md, 2026-12-20):
//! only those naming its copper and, with a check before it, only new ones.

use std::collections::BTreeSet;

use serde_json::json;
use signex_types::check::{CheckReport, CoverageGap, Finding, Severity, UNCLASSIFIED_GAP};

use crate::edit_findings::{added_on, edit_check, edit_check_before_failed};

fn finding(key: &str, items: &[&str]) -> Finding {
    Finding {
        rule: "builtin::short".into(),
        severity: Severity::Error,
        message: format!("short {key}"),
        evidence: json!({}),
        items: items.iter().map(|item| item.to_string()).collect(),
        sheet: "/b.snxpcb".into(),
        key: key.into(),
    }
}

fn report(findings: Vec<Finding>) -> CheckReport {
    CheckReport::new("drc", findings, Vec::new(), Vec::new(), Vec::new())
}

fn ids(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|id| id.to_string()).collect()
}

#[test]
fn only_a_new_finding_on_the_edits_copper_is_listed() {
    let before = report(vec![finding("old", &["t1", "t2"])]);
    let new_on_edit = finding("new", &["t9", "t2"]);
    let new_elsewhere = finding("else", &["t3", "t4"]);
    let old_on_edit = finding("old", &["t1", "t2"]);
    let after = report(vec![old_on_edit, new_on_edit.clone(), new_elsewhere]);
    let items = ids(&["t9", "t1"]);

    assert_eq!(added_on(Some(&before), &after, &items), vec![new_on_edit]);
    assert!(
        added_on(Some(&after), &after, &items).is_empty(),
        "nothing new"
    );
}

#[test]
fn without_a_check_before_every_finding_on_the_copper_is_listed() {
    let on_copper = finding("a", &["t9", "t2"]);
    let after = report(vec![on_copper.clone(), finding("b", &["t3", "t4"])]);

    assert_eq!(added_on(None, &after, &ids(&["t9"])), vec![on_copper]);
}

/// A report whose run skipped a part, said by `warning` and typed `code`.
fn skipped(findings: Vec<Finding>, warning: &str, code: &str) -> CheckReport {
    let gap = CoverageGap {
        code: code.into(),
        message: warning.into(),
    };
    CheckReport::new(
        "drc",
        findings,
        Vec::new(),
        Vec::new(),
        vec![warning.into()],
    )
    .with_gaps(vec![gap])
}

const POUR: &str = "drc-note-pour-not-filled";

/// #4141: a gap after the edit makes the check incomplete; its findings
/// are partial, never the result.
#[test]
fn a_gap_after_the_edit_leaves_the_findings_partial() {
    let on_copper = finding("a", &["t9"]);
    let after = skipped(vec![on_copper.clone()], "pour p not filled", POUR);
    let checked = edit_check(None, &after, &ids(&["t9"]));

    assert_eq!(checked.complete(), None);
    assert_eq!(checked.partial(), [on_copper]);
    let coverage = checked.coverage();
    assert!(!coverage.is_complete());
    assert!(coverage.is_novelty_certain(), "no check before");
    assert_eq!(coverage.after[0].code, POUR);
    assert_eq!(coverage.before, None);
}

/// #4141: a gap only before the edit leaves which findings are new
/// uncertain; the check after it covered the board.
#[test]
fn a_gap_only_before_the_edit_makes_novelty_uncertain() {
    let before = skipped(Vec::new(), "pour p not filled", POUR);
    let after = report(vec![finding("a", &["t9"])]);
    let checked = edit_check(Some(&before), &after, &ids(&["t9"]));

    let coverage = checked.coverage();
    assert!(coverage.after.is_empty());
    assert!(!coverage.is_novelty_certain());
    assert!(!coverage.is_complete());
    assert_eq!(checked.complete(), None);
    assert_eq!(checked.partial().len(), 1);
}

/// #4141, #4139: an incomplete check before the edit is no baseline. A
/// finding it shares by key with the check after is kept, partial, with
/// novelty uncertain, never taken away as old.
#[test]
fn an_incomplete_baseline_takes_away_no_finding_it_shares() {
    let shared = finding("k", &["t1", "t9"]);
    let before = skipped(vec![shared.clone()], "pour p not filled", POUR);
    let after = report(vec![shared.clone()]);
    let items = ids(&["t1"]);

    assert_eq!(
        added_on(Some(&before), &after, &items),
        vec![shared.clone()]
    );
    let checked = edit_check(Some(&before), &after, &items);
    assert_eq!(checked.complete(), None);
    assert_eq!(checked.partial(), [shared]);
    assert!(!checked.coverage().is_novelty_certain());
}

/// The control: the same finding in a complete check before the edit is
/// old, and taken away.
#[test]
fn a_complete_baseline_takes_away_the_finding_it_shares() {
    let shared = finding("k", &["t1", "t9"]);
    let before = report(vec![shared.clone()]);
    let after = report(vec![shared]);
    let checked = edit_check(Some(&before), &after, &ids(&["t1"]));

    assert_eq!(checked.complete(), Some(&[][..]));
    assert!(checked.coverage().is_novelty_certain());
}

/// #4141: the check before the edit failed: the after pass's findings on
/// the copper are kept, as partial ones whose novelty is uncertain.
#[test]
fn a_failed_check_before_keeps_the_after_findings_as_partial() {
    let on_copper = finding("a", &["t9"]);
    let after = report(vec![on_copper.clone(), finding("b", &["t3"])]);
    let failed = CoverageGap {
        code: "check_failed".into(),
        message: "the before check failed".into(),
    };
    let checked = edit_check_before_failed(&after, &ids(&["t9"]), failed.clone());

    assert_eq!(checked.complete(), None);
    assert_eq!(checked.partial(), [on_copper]);
    let coverage = checked.coverage();
    assert!(coverage.after.is_empty());
    assert_eq!(coverage.before, Some(vec![failed]));
    assert!(!coverage.is_novelty_certain());
}

/// A caution is no gap: the check is complete, and a complete check has
/// no partial findings.
#[test]
fn a_caution_only_check_is_complete() {
    let caution = "a rule lowers the clearance";
    let after = CheckReport::new(
        "drc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![caution.into()],
    )
    .with_cautions(vec![caution.into()]);
    let checked = edit_check(Some(&after), &after, &ids(&["t9"]));

    assert!(checked.coverage().is_complete(), "{checked:?}");
    assert_eq!(checked.complete(), Some(&[][..]));
    assert!(checked.partial().is_empty());
}

/// A report that skipped a part but typed no gap is never read as
/// complete: its skipped warning is an unclassified gap.
#[test]
fn an_untyped_skip_is_an_unclassified_gap() {
    let warning = "sheet b could not be read";
    let after = CheckReport::new(
        "drc",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        vec![warning.into()],
    );
    let checked = edit_check(None, &after, &ids(&["t9"]));

    let gaps = &checked.coverage().after;
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0].code, UNCLASSIFIED_GAP);
    assert_eq!(gaps[0].message, warning);
}
