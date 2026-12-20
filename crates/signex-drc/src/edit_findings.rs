//! The findings an edit made on its own copper (docs/DECISIONS.md,
//! 2026-12-20, P5 and P6): what a check after the edit finds that the check
//! before it did not, about the items the edit added or moved. A route
//! command lists them in its answer; a footprint move warns of the shorts
//! of the tracks it dragged. See `docs/CLI.md`, "Routing a board".

use std::collections::BTreeSet;

use signex_types::check::{CheckReport, Finding};

/// The findings of `after` whose key `before` does not have and that name
/// one of `items` (each id as a finding's `items` writes it), in `after`'s
/// order. A finding the board had before the edit is never listed, nor one
/// about copper the edit did not touch.
pub fn added_on(
    before: &CheckReport,
    after: &CheckReport,
    items: &BTreeSet<String>,
) -> Vec<Finding> {
    let earlier: BTreeSet<&str> = (before.findings.iter())
        .map(|finding| finding.key.as_str())
        .collect();
    (after.findings.iter())
        .filter(|finding| !earlier.contains(finding.key.as_str()))
        .filter(|finding| finding.items.iter().any(|item| items.contains(item)))
        .cloned()
        .collect()
}
