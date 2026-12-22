//! #4158 (Hakan, 2026-12-21, option A): a baseline comparison says only
//! what both runs observed. `new` needs a complete earlier run and `gone` a
//! complete current one; an uncertain side is `null`, its keys move to
//! `unconfirmed` or `unobserved`, and `baseline.coverage` says why. A
//! comparison of two complete runs answers byte for byte as before.

use serde_json::{Value, json};

use super::*;

const SKIPPED_SHEET: &str = "ERC: sheet /p/child.snxsch was not read";
const POUR_NOT_FILLED: &str = "drc-note-pour-not-filled";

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

fn complete(keys: &[&str]) -> KeptBaseline {
    report(keys, &[]).kept_baseline()
}

/// A kept run of `keys` that did not fill a pour (a typed DRC gap).
fn pour_not_filled(keys: &[&str]) -> KeptBaseline {
    let gap = CoverageGap {
        code: POUR_NOT_FILLED.into(),
        message: "DRC: pour P1 was not filled".into(),
    };
    KeptBaseline::new(keys.iter().map(|k| k.to_string()).collect(), vec![gap])
}

fn baseline_of(compared: &CheckReport) -> Value {
    serde_json::to_value(compared).expect("serialises")["baseline"].clone()
}

#[test]
fn a_complete_comparison_answers_byte_for_byte_as_before() {
    let compared = CheckReport {
        run: 2,
        ..report(&["k1", "k3"], &[])
    }
    .compared_with(1, &complete(&["k1", "k2"]));
    let text = serde_json::to_string(&compared).expect("serialises");
    assert_eq!(
        text,
        r#"{"check":"erc","run":2,"findings":[{"rule":"builtin::unused_pin","severity":"warning","message":"finding k1","evidence":{},"items":["k1"],"sheet":"/p/top.snxsch","key":"k1"},{"rule":"builtin::unused_pin","severity":"warning","message":"finding k3","evidence":{},"items":["k3"],"sheet":"/p/top.snxsch","key":"k3"}],"waived":[],"lapsed":[],"warnings":[],"incomplete":false,"baseline":{"run":1,"new":["k3"],"gone":["k2"]}}"#
    );
}

/// Complete before, incomplete now: `k2` was not observed by this run, so
/// `gone` is `null` and `k2` is `unobserved`; `new` stays exact.
#[test]
fn an_incomplete_run_never_reads_an_earlier_finding_it_did_not_see_as_gone() {
    let compared =
        report(&["k1", "k3"], &[SKIPPED_SHEET]).compared_with(1, &complete(&["k1", "k2"]));
    assert_eq!(
        baseline_of(&compared),
        json!({
            "run": 1, "new": ["k3"], "gone": null, "unobserved": ["k2"],
            "coverage": {
                "status": "incomplete", "novelty": "certain", "resolution": "uncertain",
                "reasons": [{"pass": "current", "code": UNCLASSIFIED_GAP, "message": SKIPPED_SHEET}]
            }
        })
    );
}

/// Incomplete before, complete now: the earlier run may have missed `k2`,
/// so `new` is `null` and `k2` is `unconfirmed`; `gone` stays exact.
#[test]
fn an_incomplete_baseline_never_establishes_a_finding_as_new() {
    let compared = report(&["k1", "k2"], &[]).compared_with(4, &pour_not_filled(&["k1", "k9"]));
    assert_eq!(
        baseline_of(&compared),
        json!({
            "run": 4, "new": null, "gone": ["k9"], "unconfirmed": ["k2"],
            "coverage": {
                "status": "incomplete", "novelty": "uncertain", "resolution": "certain",
                "reasons": [{"pass": "baseline", "code": POUR_NOT_FILLED, "message": "DRC: pour P1 was not filled"}]
            }
        })
    );
}

/// Both incomplete: neither side is established; the earlier run's gaps
/// come first in `reasons`.
#[test]
fn two_incomplete_runs_establish_neither_new_nor_gone() {
    let compared = report(&["k2"], &[SKIPPED_SHEET]).compared_with(1, &pour_not_filled(&["k1"]));
    assert_eq!(
        baseline_of(&compared),
        json!({
            "run": 1, "new": null, "gone": null, "unconfirmed": ["k2"], "unobserved": ["k1"],
            "coverage": {
                "status": "incomplete", "novelty": "uncertain", "resolution": "uncertain",
                "reasons": [
                    {"pass": "baseline", "code": POUR_NOT_FILLED, "message": "DRC: pour P1 was not filled"},
                    {"pass": "current", "code": UNCLASSIFIED_GAP, "message": SKIPPED_SHEET}
                ]
            }
        })
    );
}

/// An uncertain side is an explicit `null` even with no candidate, so an
/// empty list never reads as "nothing new" or "nothing fixed".
#[test]
fn an_uncertain_side_is_null_even_with_no_candidates() {
    let compared = report(&["k1"], &[SKIPPED_SHEET]).compared_with(1, &pour_not_filled(&["k1"]));
    let baseline = baseline_of(&compared);
    assert_eq!(baseline.get("new"), Some(&Value::Null), "{baseline}");
    assert_eq!(baseline.get("gone"), Some(&Value::Null), "{baseline}");
    assert!(
        baseline.as_object().unwrap().contains_key("new"),
        "{baseline}"
    );
    assert!(
        baseline.as_object().unwrap().contains_key("gone"),
        "{baseline}"
    );
    assert_eq!(baseline["unconfirmed"], json!([]), "{baseline}");
    assert_eq!(baseline["unobserved"], json!([]), "{baseline}");
}

/// A caution is no gap: a run with only cautions compares as complete.
#[test]
fn a_run_with_only_cautions_compares_as_complete() {
    let caution = "DRC: rule `fine` lowers the clearance";
    let now = report(&["k1"], &[caution]).with_cautions(vec![caution.into()]);
    let earlier = report(&["k1"], &[caution]).with_cautions(vec![caution.into()]);
    let compared = now.compared_with(1, &earlier.kept_baseline());
    assert_eq!(
        baseline_of(&compared),
        json!({"run": 1, "new": [], "gone": []})
    );
}

/// The current run's findings and warnings stay whole: only the
/// comparison is qualified.
#[test]
fn an_incomplete_comparison_keeps_the_runs_findings_and_its_reasons() {
    let compared =
        report(&["k1", "k3"], &[SKIPPED_SHEET]).compared_with(1, &complete(&["k1", "k2"]));
    let answer = serde_json::to_value(&compared).expect("serialises");
    let keys: Vec<&str> = (answer["findings"].as_array().expect("findings").iter())
        .filter_map(|f| f["key"].as_str())
        .collect();
    assert_eq!(keys, ["k1", "k3"], "{answer}");
    assert_eq!(answer["warnings"], json!([SKIPPED_SHEET]), "{answer}");
    assert_eq!(answer["incomplete"], json!(true), "{answer}");
}

#[test]
fn a_qualified_comparison_reads_back() {
    let compared = report(&["k2"], &[SKIPPED_SHEET]).compared_with(1, &pour_not_filled(&["k1"]));
    let value = serde_json::to_value(&compared).expect("serialises");
    let back: CheckReport = serde_json::from_value(value).expect("reads back");
    assert_eq!(back.baseline, compared.baseline);
}

/// A kept run keeps its gaps, typed or not, and only a complete run may be
/// reused by a later (incremental) run, #4139.
#[test]
fn only_a_complete_kept_run_is_reusable() {
    let full = report(&["k1"], &[]).kept_baseline();
    assert!(full.is_complete() && full.is_reuse_eligible());
    assert_eq!(full.keys(), ["k1"]);

    let skipped = report(&["k1"], &[SKIPPED_SHEET]).kept_baseline();
    assert!(!skipped.is_complete() && !skipped.is_reuse_eligible());
    assert_eq!(
        skipped.gaps(),
        [CoverageGap {
            code: UNCLASSIFIED_GAP.into(),
            message: SKIPPED_SHEET.into()
        }]
    );
    assert!(!pour_not_filled(&[]).is_reuse_eligible());
}
