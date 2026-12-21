//! #4158: a baseline comparison may only say what both runs observed. An
//! incomplete current run cannot establish that an earlier finding is gone;
//! a complete comparison answers byte for byte as before.
//!
//! The wire shape of a qualified comparison is not decided yet, so these
//! tests are shape-neutral: a key "reads as fixed" only while `baseline` is
//! today's unqualified `{run, new, gone}` object and lists it in `gone`.
//! Any decided shape (a qualifier on `baseline`, a sibling `baseline_*`
//! field, a refused comparison, a `gone` that leaves the key out) passes.
//!
//! The earlier run's completeness cannot reach `compared_with` today (it
//! takes the earlier keys only), so the incomplete-baseline cases live with
//! the app's `check_baseline_tests`, where the kept run is recorded.

use serde_json::{Value, json};

use super::*;

fn finding(key: &str) -> Finding {
    Finding {
        rule: "builtin::unused_pin".into(),
        severity: Severity::Warning,
        message: format!("finding {key}"),
        evidence: json!({}),
        items: vec![key.into()],
        sheet: "/p/top.snxsch".into(),
        key: key.into(),
    }
}

/// A report of `keys`; `skipped` warnings make it incomplete.
fn report(keys: &[&str], skipped: &[&str]) -> CheckReport {
    CheckReport::new(
        "erc",
        keys.iter().map(|k| finding(k)).collect(),
        Vec::new(),
        Vec::new(),
        skipped.iter().map(|w| w.to_string()).collect(),
    )
}

fn earlier(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

/// `baseline` when it is today's unqualified `{run, new, gone}` object and
/// the answer carries no other `baseline*` field.
fn unqualified(answer: &Value) -> Option<&Map<String, Value>> {
    let baseline = answer.get("baseline")?.as_object()?;
    let plain = baseline.len() == 3
        && ["run", "new", "gone"]
            .iter()
            .all(|k| baseline.contains_key(*k));
    let sibling =
        (answer.as_object()?.keys()).any(|k| k.starts_with("baseline") && k != "baseline");
    (plain && !sibling).then_some(baseline)
}

fn reads_as_fixed(answer: &Value, key: &str) -> bool {
    unqualified(answer).is_some_and(|b| {
        b["gone"]
            .as_array()
            .is_some_and(|g| g.contains(&json!(key)))
    })
}

#[test]
fn a_complete_comparison_answers_byte_for_byte_as_before() {
    let compared = CheckReport {
        run: 2,
        ..report(&["k1", "k3"], &[])
    }
    .compared_with(1, &earlier(&["k1", "k2"]));
    let text = serde_json::to_string(&compared).expect("serialises");
    assert_eq!(
        text,
        r#"{"check":"erc","run":2,"findings":[{"rule":"builtin::unused_pin","severity":"warning","message":"finding k1","evidence":{},"items":["k1"],"sheet":"/p/top.snxsch","key":"k1"},{"rule":"builtin::unused_pin","severity":"warning","message":"finding k3","evidence":{},"items":["k3"],"sheet":"/p/top.snxsch","key":"k3"}],"waived":[],"lapsed":[],"warnings":[],"incomplete":false,"baseline":{"run":1,"new":["k3"],"gone":["k2"]}}"#
    );
}

/// Complete earlier run, incomplete current run: `k2` was not observed by
/// the current run, so nothing may read it as fixed.
#[test]
fn an_incomplete_run_never_reads_an_earlier_finding_it_did_not_see_as_gone() {
    let compared = report(&["k1"], &["ERC: sheet /p/child.snxsch was not read"])
        .compared_with(1, &earlier(&["k1", "k2"]));
    let answer = serde_json::to_value(&compared).expect("serialises");
    assert!(!reads_as_fixed(&answer, "k2"), "{answer}");
}

/// The current run's findings stay whole however the comparison is
/// qualified: only the comparison is in question, not what the run saw.
#[test]
fn an_incomplete_comparison_keeps_the_runs_findings_and_its_reasons() {
    let skipped = "ERC: sheet /p/child.snxsch was not read";
    let compared = report(&["k1", "k3"], &[skipped]).compared_with(1, &earlier(&["k1", "k2"]));
    let answer = serde_json::to_value(&compared).expect("serialises");
    let keys: Vec<&str> = (answer["findings"].as_array().expect("findings").iter())
        .filter_map(|f| f["key"].as_str())
        .collect();
    assert_eq!(keys, ["k1", "k3"], "{answer}");
    assert_eq!(answer["warnings"], json!([skipped]), "{answer}");
    assert_eq!(answer["incomplete"], json!(true), "{answer}");
}
