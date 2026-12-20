//! P5, P6: only the findings that are new and name the edit's copper.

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

#[test]
fn only_a_new_finding_on_the_edits_copper_is_listed() {
    let before = report(vec![finding("old", &["t1", "t2"])]);
    let new_on_edit = finding("new", &["t9", "t2"]);
    let new_elsewhere = finding("else", &["t3", "t4"]);
    let old_on_edit = finding("old", &["t1", "t2"]);
    let after = report(vec![old_on_edit, new_on_edit.clone(), new_elsewhere]);
    let items: BTreeSet<String> = ["t9", "t1"].iter().map(|id| id.to_string()).collect();

    assert_eq!(added_on(&before, &after, &items), vec![new_on_edit]);
    assert!(added_on(&after, &after, &items).is_empty(), "nothing new");
}
