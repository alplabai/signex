//! #4158: the answer of `check_erc`, `check_drc` and `check_requirements`
//! with `baseline=<run>` in the four combinations of a complete and an
//! incomplete earlier and current run. All three share `check_answer`, which
//! records the run (`CheckRuns`) and compares it with the kept one, so each
//! case runs once per check through that path with a report it is handed.
//!
//! Each case checks two things: the shape-neutral rule (a key "reads as new"
//! or "reads as fixed" while `baseline` is a plain `{run, new, gone}` object
//! listing it), and the decided shape (Hakan, 2026-12-21, option A): an
//! uncertain side is `null`, its keys are under `unconfirmed` or
//! `unobserved`, and `baseline.coverage` says why.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use signex_types::check::{CheckReport, Finding, Severity, UNCLASSIFIED_GAP};

use super::check_run::{CheckFinished, CheckRequested};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::erc::ERC_CHECK;
use crate::app::handlers::{DRC_CHECK, REQUIREMENTS_CHECK};
use crate::keymap::AppCommandId;

const CHECKS: [(&str, &str); 3] = [
    (ERC_CHECK, "check_erc"),
    (DRC_CHECK, "check_drc"),
    (REQUIREMENTS_CHECK, "check_requirements"),
];

const SKIPPED: &str = "a part of the design was not checked";

fn finding(key: &str) -> Finding {
    Finding {
        rule: "rule::x".into(),
        severity: Severity::Error,
        message: format!("finding {key}"),
        evidence: json!({}),
        items: vec![key.into()],
        sheet: "/p/demo.snxprj".into(),
        key: key.into(),
    }
}

/// A report of `check` with findings `keys`, incomplete when `complete` is
/// false (one warning that is no caution).
fn report(check: &str, keys: &[&str], complete: bool) -> CheckReport {
    let warnings = if complete {
        Vec::new()
    } else {
        vec![SKIPPED.to_string()]
    };
    CheckReport::new(
        check,
        keys.iter().map(|k| finding(k)).collect(),
        Vec::new(),
        Vec::new(),
        warnings,
    )
}

/// Answer a finished run of `check` over one scope, as `check_answer` does
/// when the worker lands.
fn answer(
    app: &mut Signex,
    (check, command): (&'static str, &str),
    report: CheckReport,
    baseline: Option<u64>,
) -> Value {
    let scope = Path::new("/p/demo.snxprj").to_path_buf();
    let finished = CheckFinished {
        request: CheckRequested {
            ticket: 0,
            command: AppCommandId::new(command).expect("a catalog id"),
            args: CommandArgs::default(),
            check,
            document: scope.clone(),
            scope,
            baseline,
            drc_run: None,
        },
        report: Arc::new(Ok(report)),
        drc_run: None,
    };
    match app.check_answer(&finished) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{command}: not answered: {other:?}"),
    }
}

/// The run `earlier`, then `now` compared with it: the second answer.
fn compare(check: (&'static str, &str), earlier: CheckReport, now: CheckReport) -> Value {
    let mut app = Signex::new().0;
    let first = answer(&mut app, check, earlier, None);
    let run = first["run"].as_u64().expect("numbered");
    answer(&mut app, check, now, Some(run))
}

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

fn listed(answer: &Value, list: &str, key: &str) -> bool {
    unqualified(answer).is_some_and(|b| b[list].as_array().is_some_and(|l| l.contains(&json!(key))))
}

pub(super) fn reads_as_new(answer: &Value, key: &str) -> bool {
    listed(answer, "new", key)
}

pub(super) fn reads_as_fixed(answer: &Value, key: &str) -> bool {
    listed(answer, "gone", key)
}

/// Each check's failure, so one run of the test names all three.
fn failures(case: impl Fn((&'static str, &str)) -> Option<String>) -> Vec<String> {
    CHECKS.into_iter().filter_map(case).collect()
}

/// Complete before and now: `new` and `gone` are exact, and the answer is
/// today's, byte for byte (only `check` differs between the checks).
#[test]
fn a_complete_run_against_a_complete_baseline_answers_byte_for_byte_as_before() {
    for check in CHECKS {
        let now = compare(
            check,
            report(check.0, &["k1", "k2"], true),
            report(check.0, &["k1", "k3"], true),
        );
        let expected = format!(
            r#"{{"baseline":{{"gone":["k2"],"new":["k3"],"run":1}},"check":"{}","findings":[{{"evidence":{{}},"items":["k1"],"key":"k1","message":"finding k1","rule":"rule::x","severity":"error","sheet":"/p/demo.snxprj"}},{{"evidence":{{}},"items":["k3"],"key":"k3","message":"finding k3","rule":"rule::x","severity":"error","sheet":"/p/demo.snxprj"}}],"incomplete":false,"lapsed":[],"run":2,"waived":[],"warnings":[]}}"#,
            check.0
        );
        assert_eq!(
            serde_json::to_string(&now).unwrap(),
            expected,
            "{}",
            check.1
        );
    }
}

/// Incomplete before, complete now: `k2` may be a finding the earlier run
/// could not see, so the answer must not establish it as new.
#[test]
fn an_incomplete_baseline_never_establishes_a_finding_as_new() {
    let failed = failures(|check| {
        let now = compare(
            check,
            report(check.0, &["k1"], false),
            report(check.0, &["k1", "k2"], true),
        );
        let expected = json!({
            "run": 1, "new": null, "gone": [], "unconfirmed": ["k2"],
            "coverage": {"status": "incomplete", "novelty": "uncertain", "resolution": "certain",
                "reasons": [{"pass": "baseline", "code": UNCLASSIFIED_GAP, "message": SKIPPED}]}
        });
        (reads_as_new(&now, "k2") || now["baseline"] != expected)
            .then(|| format!("{}: {now}", check.1))
    });
    assert!(
        failed.is_empty(),
        "k2 reads as new against an incomplete baseline:\n{}",
        failed.join("\n")
    );
}

/// Complete before, incomplete now: the current run did not observe `k2`,
/// so the answer must not read it as fixed.
#[test]
fn an_incomplete_run_never_reads_an_unobserved_finding_as_fixed() {
    let failed = failures(|check| {
        let now = compare(
            check,
            report(check.0, &["k1", "k2"], true),
            report(check.0, &["k1"], false),
        );
        let expected = json!({
            "run": 1, "new": [], "gone": null, "unobserved": ["k2"],
            "coverage": {"status": "incomplete", "novelty": "certain", "resolution": "uncertain",
                "reasons": [{"pass": "current", "code": UNCLASSIFIED_GAP, "message": SKIPPED}]}
        });
        (reads_as_fixed(&now, "k2") || now["baseline"] != expected)
            .then(|| format!("{}: {now}", check.1))
    });
    assert!(
        failed.is_empty(),
        "k2 reads as fixed by an incomplete run:\n{}",
        failed.join("\n")
    );
}

/// Incomplete on both sides: neither a new nor a fixed finding can be
/// established.
#[test]
fn two_incomplete_runs_establish_neither_new_nor_fixed() {
    let failed = failures(|check| {
        let now = compare(
            check,
            report(check.0, &["k1"], false),
            report(check.0, &["k2"], false),
        );
        let expected = json!({
            "run": 1, "new": null, "gone": null, "unconfirmed": ["k2"], "unobserved": ["k1"],
            "coverage": {"status": "incomplete", "novelty": "uncertain", "resolution": "uncertain",
                "reasons": [
                    {"pass": "baseline", "code": UNCLASSIFIED_GAP, "message": SKIPPED},
                    {"pass": "current", "code": UNCLASSIFIED_GAP, "message": SKIPPED}
                ]}
        });
        (reads_as_new(&now, "k2") || reads_as_fixed(&now, "k1") || now["baseline"] != expected)
            .then(|| format!("{}: {now}", check.1))
    });
    assert!(
        failed.is_empty(),
        "an incomplete comparison reads as exact:\n{}",
        failed.join("\n")
    );
}

/// Whatever the comparison says, the current run's findings and why it is
/// incomplete stay in the answer.
#[test]
fn an_incomplete_comparison_keeps_the_runs_findings_and_reasons() {
    for check in CHECKS {
        let now = compare(
            check,
            report(check.0, &["k1"], false),
            report(check.0, &["k1", "k2"], false),
        );
        let keys: Vec<&str> = (now["findings"].as_array().expect("findings").iter())
            .filter_map(|f| f["key"].as_str())
            .collect();
        assert_eq!(keys, ["k1", "k2"], "{}: {now}", check.1);
        assert_eq!(now["warnings"], json!([SKIPPED]), "{}: {now}", check.1);
        assert_eq!(now["incomplete"], json!(true), "{}: {now}", check.1);
    }
}
