//! The Messages lines a finished refresh leaves: one line per distributor
//! and reason that failed, naming the distributor and why, then one summary.
//! What was fetched is kept, so a partial run says both.

use std::collections::BTreeMap;
use std::sync::Arc;

use signex_i18n::{I18n, ids, t};

use super::job::RefreshOutcome;
use crate::library::pricing::LineLevel;

/// The lines for `outcome`, in the order they are logged, as plain text for
/// the Messages panel (no bidi isolation marks around the names).
pub fn message_lines(
    i18n: &I18n,
    outcome: &Result<RefreshOutcome, String>,
) -> Vec<(LineLevel, String)> {
    let mut lines = worded_lines(i18n, outcome);
    for (_, line) in &mut lines {
        line.retain(|c| c != '\u{2068}' && c != '\u{2069}');
    }
    lines
}

fn worded_lines(i18n: &I18n, outcome: &Result<RefreshOutcome, String>) -> Vec<(LineLevel, String)> {
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(why) => {
            let line = t!(i18n, ids::BOM_STUDIO_REFRESH_NOT_RUN, "why" => why.clone());
            return vec![(LineLevel::Warning, line.into_string())];
        }
    };
    let mut lines = Vec::new();
    let (mut updated, mut failed) = (0usize, 0usize);
    // (distributor, reason) -> parts, so one dead endpoint is one line.
    let mut grouped: BTreeMap<(String, String), usize> = BTreeMap::new();
    for library in &outcome.libraries {
        let report = match &library.result {
            Ok(report) => report,
            Err(why) => {
                let line = t!(
                    i18n,
                    ids::BOM_STUDIO_REFRESH_LIBRARY_FAILED,
                    "library" => library.name.clone(),
                    "why" => why.clone()
                );
                lines.push((LineLevel::Warning, line.into_string()));
                continue;
            }
        };
        updated += report.store.stored;
        for failure in &report.failures {
            let who = failure.distributor.clone().unwrap_or_default();
            *grouped.entry((who, failure.detail.clone())).or_default() += 1;
        }
        for dropped in &report.store.dropped {
            let key = (dropped.distributor.clone(), dropped.reason.clone());
            *grouped.entry(key).or_default() += 1;
        }
    }
    for ((distributor, why), count) in &grouped {
        failed += count;
        let line = t!(
            i18n,
            ids::BOM_STUDIO_REFRESH_FAILED,
            "distributor" => distributor.clone(),
            "count" => *count,
            "why" => why.clone()
        );
        lines.push((LineLevel::Warning, line.into_string()));
    }
    let (level, summary) = if failed == 0 && lines.is_empty() {
        (
            LineLevel::Info,
            t!(i18n, ids::BOM_STUDIO_REFRESH_DONE, "count" => updated),
        )
    } else if updated == 0 {
        (LineLevel::Warning, t!(i18n, ids::BOM_STUDIO_REFRESH_NONE))
    } else {
        (
            LineLevel::Warning,
            t!(i18n, ids::BOM_STUDIO_REFRESH_PARTIAL, "updated" => updated, "failed" => failed),
        )
    };
    lines.push((level, summary.into_string()));
    lines
}

/// The libraries to re-read, so the tab's next build sees the new prices.
pub fn reload_paths(outcome: &Arc<Result<RefreshOutcome, String>>) -> Vec<std::path::PathBuf> {
    match outcome.as_ref() {
        Ok(outcome) => outcome.changed_paths(),
        Err(_) => Vec::new(),
    }
}
