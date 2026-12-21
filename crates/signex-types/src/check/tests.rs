use serde_json::json;

use super::*;

fn finding(key: &str) -> Finding {
    Finding {
        rule: "builtin::unused_pin".into(),
        severity: Severity::Warning,
        message: format!("finding {key}"),
        evidence: json!({"z": 1, "a": 2}),
        items: vec!["0190a1b2-0000-7000-8000-000000000001".into()],
        sheet: "/p/top.snxsch".into(),
        key: key.into(),
    }
}

fn report(keys: &[&str]) -> CheckReport {
    CheckReport::new(
        "erc",
        keys.iter().map(|k| finding(k)).collect(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
}

#[test]
fn a_report_serialises_to_the_shared_shape() {
    let mut report = report(&["k1"]);
    report.run = 3;
    let value = serde_json::to_value(&report).expect("serialises");
    assert_eq!(
        value,
        json!({
            "check": "erc",
            "run": 3,
            "findings": [{
                "rule": "builtin::unused_pin",
                "severity": "warning",
                "message": "finding k1",
                "evidence": {"a": 2, "z": 1},
                "items": ["0190a1b2-0000-7000-8000-000000000001"],
                "sheet": "/p/top.snxsch",
                "key": "k1",
            }],
            "waived": [],
            "lapsed": [],
            "warnings": [],
            "incomplete": false,
        })
    );
    let back: CheckReport = serde_json::from_value(value).expect("reads back");
    assert_eq!(back, report);
}

/// #3887 (Caner, 2026-12-13): a run that skipped a part (a sheet it did not
/// read, a rules file it did not load) is `incomplete`, in the report and in
/// its JSON; a run with no such warning is not.
#[test]
fn a_report_with_a_skipped_part_is_incomplete_and_a_full_one_is_not() {
    let skipped = CheckReport::new(
        "erc",
        vec![finding("k1")],
        Vec::new(),
        Vec::new(),
        vec!["ERC: sheet /p/child.snxsch could not be read (bad)".into()],
    );
    assert!(skipped.incomplete);
    let value = serde_json::to_value(&skipped).expect("serialises");
    assert_eq!(value["incomplete"], json!(true), "{value}");

    let full = report(&["k1"]);
    assert!(!full.incomplete);
    let value = serde_json::to_value(&full).expect("serialises");
    assert_eq!(value["incomplete"], json!(false), "{value}");
}

/// #3919: a report whose only warnings are cautions (warnings about the
/// rules chosen) covered the design: not `incomplete`, its `warnings` still
/// listed and its JSON without a `cautions` field. One more warning that is
/// no caution makes it incomplete.
#[test]
fn a_report_with_only_cautions_is_not_incomplete() {
    let lowered = "DRC rule 'tight' lowers net class 'Hv' clearance 0.6 → 0.2 mm";
    let warnings = |extra: &[&str]| {
        let mut all = vec![lowered.to_string()];
        all.extend(extra.iter().map(|text| text.to_string()));
        CheckReport::new("drc", Vec::new(), Vec::new(), Vec::new(), all)
            .with_cautions(vec![lowered.to_string()])
    };
    let only = warnings(&[]);
    assert!(!only.incomplete);
    assert_eq!(only.warnings, [lowered]);
    assert_eq!(only.skipped_part_count(), 0);
    let value = serde_json::to_value(&only).expect("serialises");
    assert_eq!(value["incomplete"], json!(false), "{value}");
    assert_eq!(value["warnings"], json!([lowered]), "{value}");
    assert!(value.get("cautions").is_none(), "{value}");

    let mixed = warnings(&["DRC rules: 1 written rule(s) not applied"]);
    assert!(mixed.incomplete);
    assert_eq!(mixed.skipped_part_count(), 1);
}

#[test]
fn the_same_report_serialises_to_the_same_text() {
    let a = serde_json::to_string(&report(&["k1", "k2"])).unwrap();
    let b = serde_json::to_string(&report(&["k1", "k2"])).unwrap();
    assert_eq!(a, b);
    // The evidence object's keys come out sorted, whatever order they were given in.
    assert!(a.contains(r#""evidence":{"a":2,"z":1}"#), "{a}");
}

#[test]
fn a_repeated_key_is_numbered_in_report_order() {
    let report = report(&["k1", "k2", "k1", "k1"]);
    assert_eq!(report.keys(), ["k1", "k1#2", "k1#3", "k2"]);
}

#[test]
fn findings_given_in_any_order_make_the_same_report() {
    let mut error = finding("e");
    error.severity = Severity::Error;
    let mut other_sheet = finding("a");
    other_sheet.sheet = "/p/a.snxsch".into();
    let mut moved = finding("k1");
    moved.evidence = json!({"at": [1, 2]});
    let given = [finding("k2"), error, finding("k1"), other_sheet, moved];
    let forwards = CheckReport::new("erc", given.to_vec(), Vec::new(), Vec::new(), Vec::new());
    let mut reversed = given.to_vec();
    reversed.reverse();
    let backwards = CheckReport::new("erc", reversed, Vec::new(), Vec::new(), Vec::new());
    assert_eq!(forwards, backwards);
    // By sheet, then errors first; two findings with one key are told apart
    // by their evidence, so each keeps the same numbered key.
    assert_eq!(forwards.keys(), ["a", "e", "k1", "k1#2", "k2"]);
    assert_eq!(forwards.findings[3].evidence, json!({"at": [1, 2]}));
}

#[test]
fn waived_keys_are_unique_among_the_waived() {
    let waived = vec![
        WaivedFinding {
            finding: finding("w"),
            waiver: json!({}),
        },
        WaivedFinding {
            finding: finding("w"),
            waiver: json!({}),
        },
    ];
    let report = CheckReport::new("erc", vec![finding("w")], waived, Vec::new(), Vec::new());
    assert_eq!(report.keys(), ["w"]);
    let waived: Vec<_> = report
        .waived
        .iter()
        .map(|w| w.finding.key.as_str())
        .collect();
    assert_eq!(waived, ["w", "w#2"]);
}

#[test]
fn a_comparison_lists_the_new_keys_and_the_gone_ones() {
    let earlier = report(&["k1", "k2", "k9"]).kept_baseline();
    let compared = report(&["k3", "k1", "k4"]).compared_with(7, &earlier);
    assert_eq!(
        compared.baseline,
        Some(BaselineDiff {
            run: 7,
            new: Some(vec!["k3".into(), "k4".into()]),
            gone: Some(vec!["k2".into(), "k9".into()]),
            unconfirmed: None,
            unobserved: None,
            coverage: None,
        })
    );
    assert_eq!(
        serde_json::to_value(&compared).unwrap()["baseline"],
        json!({"run": 7, "new": ["k3", "k4"], "gone": ["k2", "k9"]})
    );
}

#[test]
fn a_comparison_with_the_same_findings_has_nothing_new_or_gone() {
    let first = report(&["k1", "k2"]);
    let compared = report(&["k2", "k1"]).compared_with(1, &first.kept_baseline());
    let diff = compared.baseline.expect("compared");
    assert_eq!((diff.new, diff.gone), (Some(vec![]), Some(vec![])));
}

#[test]
fn a_report_names_its_rule_set_only_when_given_one() {
    let plain = serde_json::to_value(report(&["k1"])).unwrap();
    assert!(plain.get("rule_set").is_none(), "{plain}");
    let named = report(&["k1"]).with_rule_set(json!({"sha256": "ab"}));
    let value = serde_json::to_value(&named).unwrap();
    assert_eq!(value["rule_set"], json!({"sha256": "ab"}));
    let back: CheckReport = serde_json::from_value(value).expect("reads back");
    assert_eq!(back, named);
}

/// #2307: one waiver shape for every check, with the check's own fields.
#[test]
fn a_finding_waiver_has_the_shared_fields_and_the_check_s_own() {
    let mut extra = Map::new();
    extra.insert("key".into(), json!("k1"));
    assert_eq!(
        finding_waiver_json("builtin::clearance", "f1", "checked", extra),
        json!({"kind": "finding", "rule_id": "builtin::clearance", "fingerprint": "f1",
            "reason": "checked", "key": "k1"})
    );
}

/// #4141: a skipped warning no gap types is an unclassified gap even when
/// another one is typed; a typed one is not counted twice, a caution never.
#[test]
fn an_untyped_skip_beside_a_typed_gap_is_an_unclassified_gap() {
    let (typed, untyped, caution) = ("pour p not filled", "sheet b unread", "rule lowers");
    let warnings = vec![typed.into(), untyped.into(), caution.into()];
    let gap = CoverageGap {
        code: "drc-note-pour-not-filled".into(),
        message: typed.into(),
    };
    let report = CheckReport::new("drc", Vec::new(), Vec::new(), Vec::new(), warnings)
        .with_cautions(vec![caution.into()])
        .with_gaps(vec![gap.clone()]);

    let unclassified = CoverageGap {
        code: UNCLASSIFIED_GAP.into(),
        message: untyped.into(),
    };
    assert_eq!(report.coverage_gaps(), vec![gap, unclassified]);
}

#[test]
fn a_report_lists_passed_rules_only_when_given_some() {
    let plain = serde_json::to_value(report(&["k1"])).unwrap();
    assert!(plain.get("passed").is_none(), "{plain}");
    let listed = report(&["k1"]).with_passed(vec!["req::size".into()]);
    let value = serde_json::to_value(&listed).unwrap();
    assert_eq!(value["passed"], json!(["req::size"]));
    let back: CheckReport = serde_json::from_value(value).expect("reads back");
    assert_eq!(back, listed);
}
