//! The findings an edit made on its own copper (docs/DECISIONS.md,
//! 2026-12-20): the findings of a check after the edit that name the items
//! it added or moved and, when it moved existing items, that a check
//! before it did not have. A route command lists them in its answer; a
//! footprint move warns of the shorts of the copper it dragged. See
//! `docs/CLI.md`, "Routing a board".

use std::collections::BTreeSet;

use signex_types::check::{CheckReport, Finding};

/// The findings of `after` that name one of `items` (each id as a
/// finding's `items` writes it), in `after`'s order; with `before`, only
/// those whose key it does not have. A finding's key hashes its rule and
/// items, so `before` is needed only when `items` holds copper the board
/// already had: copper the edit made has new ids, and no finding naming it
/// can be in `before`.
pub fn added_on(
    before: Option<&CheckReport>,
    after: &CheckReport,
    items: &BTreeSet<String>,
) -> Vec<Finding> {
    let earlier: BTreeSet<&str> = (before.iter())
        .flat_map(|report| report.findings.iter())
        .map(|finding| finding.key.as_str())
        .collect();
    (after.findings.iter())
        .filter(|finding| !earlier.contains(finding.key.as_str()))
        .filter(|finding| finding.items.iter().any(|item| items.contains(item)))
        .cloned()
        .collect()
}
