//! What an edit's DRC check did not cover (#4141): the `drc_coverage` of a
//! route, via or dragging move's answer whose check is not complete (a
//! complete answer has none and keeps its shape), and the one WARN line an
//! incomplete or failed check says in Messages. Read from the typed
//! result, never from its English. See `docs/CLI.md`, "Routing a board".

use serde_json::{Value, json};
use signex_drc::edit_findings::EditCoverage;
use signex_types::check::CoverageGap;

use super::copper_findings::CheckResult;
use crate::panels::command_log::LogOutcome;

/// `answer` with the `drc_coverage` of its check that landed or failed,
/// only when the check was not complete, so a complete answer keeps its
/// shape: `incomplete` with the passes that ran, each gap, whether which
/// findings are new is certain (`novelty`) and what it found
/// (`partial_findings`); or `failed` with why.
pub(super) fn answer(answer: &mut Value, found: &CheckResult) {
    let coverage = match found {
        Ok(checked) if checked.complete().is_some() => return,
        Ok(checked) => {
            let mut coverage = incomplete(checked.coverage());
            coverage["partial_findings"] = json!(checked.partial());
            coverage
        }
        Err(failure) => json!({
            "status": "failed",
            "passes": [],
            "reasons": [reason(None, failure.code, &failure.why)],
        }),
    };
    answer["drc_coverage"] = coverage;
}

/// The `drc_coverage` of an answer whose check landed after its board
/// closed or changed: nothing it found is listed.
pub(super) fn stale(code: &str, why: &str) -> Value {
    json!({"status": "stale", "passes": [], "reasons": [reason(None, code, why)]})
}

fn incomplete(coverage: &EditCoverage) -> Value {
    let mut passes = vec!["after"];
    let mut reasons: Vec<Value> = gap_reasons("after", &coverage.after);
    if let Some(before) = &coverage.before {
        passes.push("before");
        reasons.extend(gap_reasons("before", before));
    }
    let novelty = if coverage.is_novelty_certain() {
        "certain"
    } else {
        "uncertain"
    };
    json!({"status": "incomplete", "novelty": novelty, "passes": passes, "reasons": reasons})
}

fn gap_reasons(pass: &str, gaps: &[CoverageGap]) -> Vec<Value> {
    (gaps.iter())
        .map(|gap| reason(Some(pass), &gap.code, &gap.message))
        .collect()
}

fn reason(pass: Option<&str>, code: &str, message: &str) -> Value {
    json!({"pass": pass, "code": code, "message": message})
}

/// A route's `drc_summary` for a check that did not cover everything,
/// which found `count` findings on the part it covered.
pub(super) fn incomplete_summary(coverage: &EditCoverage, count: usize) -> String {
    let why = match (coverage.after.is_empty(), coverage.is_novelty_certain()) {
        (false, true) => {
            "the check of the board after the edit did not cover all of it, so a finding may \
             be missing"
        }
        (true, _) => {
            "the check of the board before the edit failed or did not cover all of it, so \
             which findings are new is uncertain"
        }
        (false, false) => {
            "the check of the board before the edit failed or did not cover all of it, and \
             the one after the edit did not cover all of it either, so a finding may be \
             missing and which are new is uncertain"
        }
    };
    let found = match count {
        1 => "1 finding found so far".to_string(),
        n => format!("{n} findings found so far"),
    };
    format!(
        "DRC of the new copper is incomplete: {why}; {found}, listed in \
         `drc_coverage.partial_findings`"
    )
}

/// The Command Log outcome of the person's run whose check landed on the
/// board the edit left: a warning when the check is incomplete or failed.
pub(crate) fn checked_row_outcome(found: &CheckResult) -> LogOutcome {
    match found {
        Ok(checked) if checked.complete().is_some() => LogOutcome::Ok(None),
        Ok(_) => LogOutcome::Warn(INCOMPLETE_ROW.to_string()),
        Err(failure) => LogOutcome::Warn(format!("{FAILED_ROW}{}", failure.why)),
    }
}

/// The Command Log outcome of the person's run answered at once, with no
/// check in flight: a warning when its answer's `drc_coverage` says the
/// check failed or is incomplete, read from `status`; `None` otherwise.
pub(crate) fn answered_row_outcome(answer: &Value) -> Option<LogOutcome> {
    let coverage = answer.get("drc_coverage")?;
    match coverage.get("status")?.as_str()? {
        "incomplete" => Some(LogOutcome::Warn(INCOMPLETE_ROW.to_string())),
        "failed" => {
            let why = coverage["reasons"][0]["message"]
                .as_str()
                .unwrap_or_default();
            Some(LogOutcome::Warn(format!("{FAILED_ROW}{why}")))
        }
        _ => None,
    }
}

const INCOMPLETE_ROW: &str = "its DRC check is incomplete";
const FAILED_ROW: &str = "its DRC check did not run: ";

/// The one WARN line of a route's check that is incomplete or failed.
pub(super) fn warn_route(found: &CheckResult) {
    let line = match found {
        Ok(checked) => (gaps_said(checked.coverage()))
            .map(|gaps| format!("DRC of the new copper is incomplete: {gaps}")),
        Err(failure) => Some(format!(
            "DRC was not run on the new copper: {}",
            failure.why
        )),
    };
    // Worded, so Messages keeps the whole reason, its fix included.
    if let Some(line) = line {
        crate::diagnostics::log_worded_warning(line);
    }
}

/// Every gap of `coverage` as one line, each with its pass; `None` when
/// the check was complete.
pub(super) fn gaps_said(coverage: &EditCoverage) -> Option<String> {
    let after = (coverage.after.iter()).map(|gap| format!("after the edit: {}", gap.message));
    let before =
        (coverage.before.iter().flatten()).map(|gap| format!("before the edit: {}", gap.message));
    let said: Vec<String> = after.chain(before).collect();
    (!said.is_empty()).then(|| said.join("; "))
}
