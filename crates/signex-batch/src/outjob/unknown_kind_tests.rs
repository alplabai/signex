//! #4014 (Hakan, 2026-12-18): an enabled, ticked output of a kind this
//! Signex does not know is an incomplete result (exit 1); the outputs it can
//! make are still made. A job with no enabled output stays exit 2, and a
//! disabled or unticked output never changes the result. Scenario 1 (a
//! whole output beside an unknown one) is
//! `an_output_of_a_kind_this_signex_does_not_know_is_skipped_and_reported`.

use super::*;

/// The `[[outputs]]` table of an output named `Holo` of kind `hologram`.
fn hologram() -> String {
    board("Holo", "hologram")
}

/// The last stderr line of a run that skipped `Holo`.
const HOLO_GAP: &str =
    "Export Job: incomplete result, exit 1: Holo: kind 'hologram' is not written by this Signex";

/// Scenario 2: a job whose only enabled outputs are of unknown kinds writes
/// nothing, makes no folder, reports them and exits 1 (it exited 2); so
/// does a profile that ticks only such outputs.
#[test]
fn a_job_of_unknown_kinds_alone_exits_one_and_writes_nothing() {
    let holo = hologram();
    for ticked in [None, Some(("\"Holo\"", "validate = false\n"))] {
        let files = flat_with(&job_text("", &[&holo], ticked));

        let outcome = run_flat(&files, None);

        assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
        assert_eq!(outcome.stderr.last().map(String::as_str), Some(HOLO_GAP));
        let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
        assert_eq!(report["outputs"], serde_json::json!([]), "{report}");
        assert_eq!(
            report["skipped_kinds"],
            serde_json::json!([{ "name": "Holo", "kind": "hologram" }])
        );
        nothing_written(&files);
    }
}

/// Scenario 3: a job with no enabled output at all, or a profile that ticks
/// none, stays a usage error (exit 2).
#[test]
fn a_job_with_no_enabled_output_stays_exit_two() {
    let off = format!("{NET}enabled = false\n");
    for ticked in [None, Some(("\"Nets\"", "validate = false\n"))] {
        let files = flat_with(&job_text("", &[&off], ticked));

        let outcome = run_flat(&files, None);

        assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
        assert!(
            stderr(&outcome).contains("no enabled output"),
            "{:?}",
            outcome.stderr
        );
        nothing_written(&files);
    }
}

/// Scenario 4: an unknown kind that is disabled does not change the run.
#[test]
fn a_disabled_output_of_an_unknown_kind_has_no_effect() {
    let off = format!("{}enabled = false\n", hologram());
    let files = flat_with(&job_text("", &[NET, &off], None));

    let report = json(&run_flat(&files, None));

    assert_eq!(report["skipped"], serde_json::json!([]), "{report}");
    assert!(report.get("skipped_kinds").is_none(), "{report}");
    assert!(files.get("/work/p/out/flat.NET").is_some());
}

/// Scenario 5: an unknown kind the profile does not tick does not change
/// the run.
#[test]
fn an_unticked_output_of_an_unknown_kind_has_no_effect() {
    let holo = hologram();
    let ticked = Some(("\"Nets\"", "validate = false\n"));
    let files = flat_with(&job_text("", &[NET, &holo], ticked));

    let report = json(&run_flat(&files, None));

    assert_eq!(report["skipped"], serde_json::json!([]), "{report}");
    assert!(report.get("skipped_kinds").is_none(), "{report}");
    assert!(files.get("/work/p/out/flat.NET").is_some());
}
