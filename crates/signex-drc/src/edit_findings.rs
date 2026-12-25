//! The findings an edit made on its own copper (docs/DECISIONS.md,
//! 2026-12-20): the findings of a check after the edit that name the items
//! it added or moved and, when it moved existing items, that a check
//! before it did not have. A route command lists them in its answer; a
//! footprint move warns of the shorts of the copper it dragged. See
//! `docs/CLI.md`, "Routing a board".

use std::collections::BTreeSet;

use signex_types::check::{CheckReport, CoverageGap, Finding};

/// What an edit's check found on its copper, and what it did not cover.
/// Made only by [`edit_check`]; its findings are read as the result only
/// when the check was complete ([`Self::complete`]), so a partial check is
/// never taken for a full one, nor reused as a baseline (#4141, #4139).
#[derive(Debug, Clone, PartialEq)]
pub struct EditFindings {
    findings: Vec<Finding>,
    coverage: EditCoverage,
}

impl EditFindings {
    /// The findings, when every pass covered the whole board; `None` when
    /// the check was incomplete.
    pub fn complete(&self) -> Option<&[Finding]> {
        self.coverage
            .is_complete()
            .then_some(self.findings.as_slice())
    }

    /// The findings of an incomplete check: what it found on the part it
    /// covered, never the whole result. Empty for a complete check.
    pub fn partial(&self) -> &[Finding] {
        if self.coverage.is_complete() {
            &[]
        } else {
            &self.findings
        }
    }

    pub fn coverage(&self) -> &EditCoverage {
        &self.coverage
    }
}

/// What each pass of an edit's check did not cover (#4141): the check of
/// the board after the edit, and the one before it, `None` when it was not
/// run. A gap before leaves which findings are new uncertain; it hides none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditCoverage {
    pub after: Vec<CoverageGap>,
    pub before: Option<Vec<CoverageGap>>,
}

impl EditCoverage {
    /// Whether every pass that ran covered the whole board.
    pub fn is_complete(&self) -> bool {
        self.after.is_empty() && self.is_novelty_certain()
    }

    /// Whether which findings are new is certain: no check before ran, or
    /// it covered the whole board.
    pub fn is_novelty_certain(&self) -> bool {
        self.before.as_ref().is_none_or(Vec::is_empty)
    }
}

/// [`edit_check`] when the check before the edit failed (`failed`,
/// its one gap): the findings of `after` on `items`, partial, since none
/// can be told new or old; the after pass's own findings are kept.
pub fn edit_check_before_failed(
    after: &CheckReport,
    items: &BTreeSet<String>,
    failed: CoverageGap,
) -> EditFindings {
    EditFindings {
        findings: added_on(None, after, items),
        coverage: EditCoverage {
            after: after.coverage_gaps(),
            before: Some(vec![failed]),
        },
    }
}

/// The findings of `after` on `items` the edit added (`added_on`: an
/// incomplete `before` takes none away), with what each report did not
/// cover ([`CheckReport::coverage_gaps`]); a caution is no gap.
///
/// `before: None` is only right when every item in `items` has a freshly
/// allocated id the board before the edit did not have: no earlier finding
/// can then name it, so novelty is certain. An edit touching existing
/// copper must pass its `before` report.
pub fn edit_check(
    before: Option<&CheckReport>,
    after: &CheckReport,
    items: &BTreeSet<String>,
) -> EditFindings {
    EditFindings {
        findings: added_on(before, after, items),
        coverage: EditCoverage {
            after: after.coverage_gaps(),
            before: before.map(CheckReport::coverage_gaps),
        },
    }
}

/// The findings of `after` that name one of `items` (each id as a
/// finding's `items` writes it), in `after`'s order; with `before`, only
/// those whose key it does not have. A finding's key hashes its rule and
/// items, so `before` is needed only when `items` holds copper the board
/// already had: copper the edit made has new ids, and no finding naming it
/// can be in `before`.
///
/// An incomplete `before` is no baseline (#4141, #4139): nothing is taken
/// away by it, every finding on `items` is kept, and the caller's coverage
/// makes their novelty uncertain.
pub(crate) fn added_on(
    before: Option<&CheckReport>,
    after: &CheckReport,
    items: &BTreeSet<String>,
) -> Vec<Finding> {
    let baseline = before.filter(|report| report.coverage_gaps().is_empty());
    let earlier: BTreeSet<&str> = (baseline.iter())
        .flat_map(|report| report.findings.iter())
        .map(|finding| finding.key.as_str())
        .collect();
    (after.findings.iter())
        .filter(|finding| !earlier.contains(finding.key.as_str()))
        .filter(|finding| finding.items.iter().any(|item| items.contains(item)))
        .cloned()
        .collect()
}
