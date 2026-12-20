//! The findings an edit's copper made (docs/DECISIONS.md, 2026-12-20):
//! only those naming its copper and, with a check before it, only new ones.

use std::collections::BTreeSet;

use serde_json::json;
use signex_types::check::{CheckReport, Finding, Severity};

use crate::edit_findings::added_on;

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
