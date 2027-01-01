//! The design rule check status a set of fabrication files states (#4259):
//! clean, failing, or not checked, with the rules it was checked against.
//! Generate runs no check of its own; the app gives the last check of the
//! board when the board is unchanged since, an Export Job with Validate its
//! own run's. See `docs/FABRICATION_OUTPUTS.md`, "Design rule check status".

use serde_json::{Value, json};

use crate::check::{CheckReport, Severity};
use crate::project::DrcRuleSet;

/// What one design rule check found, counted as Validate counts it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DrcCounts {
    /// Findings of error severity.
    pub errors: usize,
    /// Findings of warning severity, and the cautions about the rules.
    pub warnings: usize,
    /// The report's warnings that say the run skipped a part: the items it
    /// did not check.
    pub not_checked: usize,
    /// Findings of error or warning severity a waiver of the board hides.
    /// They count in neither `errors` nor `warnings`, so a board whose only
    /// errors are waived is clean, and this count tells it apart from a
    /// board with no finding (`docs/DECISIONS.md`, 2027-01-01).
    pub waived: usize,
}

impl DrcCounts {
    /// The counts of `report`. Info findings are left out, waived ones too.
    pub fn of(report: &CheckReport) -> Self {
        let not_checked = report.skipped_part_count();
        let waived = (report.waived.iter())
            .filter(|waived| waived.finding.severity != Severity::Info)
            .count();
        let mut counts = DrcCounts {
            warnings: report.warnings.len() - not_checked,
            not_checked,
            waived,
            ..DrcCounts::default()
        };
        for finding in &report.findings {
            match finding.severity {
                Severity::Error => counts.errors += 1,
                Severity::Warning => counts.warnings += 1,
                Severity::Info => {}
            }
        }
        counts
    }

    /// Whether the check passed: no error in the rules this version
    /// evaluated, and every item checked. A check that did not cover the
    /// whole board does not pass, as in Validate. Waived findings do not
    /// count; [`Self::waived`] says how many there are.
    pub fn is_clean(&self) -> bool {
        self.errors == 0 && self.not_checked == 0
    }
}

/// Where the rules of a check came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesSource {
    /// The rules the board's project stores.
    Project,
    /// This machine's rule profile: the board's project stores none, or the
    /// board is in no project.
    MachineProfile,
    /// The built-in defaults: a headless run of a project that stores none.
    BuiltIn,
}

impl RulesSource {
    /// The word the job file writes.
    pub fn as_str(self) -> &'static str {
        match self {
            RulesSource::Project => "Project",
            RulesSource::MachineProfile => "MachineProfile",
            RulesSource::BuiltIn => "BuiltIn",
        }
    }
}

/// The rules a check applied: their source and the digest of the rule set,
/// so two checks can be told apart by their rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedRules {
    pub source: RulesSource,
    pub digest: String,
}

impl CheckedRules {
    /// The rules `set`, from `source`.
    pub fn of(source: RulesSource, set: &DrcRuleSet) -> Self {
        CheckedRules {
            source,
            digest: rules_digest(set),
        }
    }
}

/// The first 12 hex digits of [`DrcRuleSet::sha256_hex`], the hash
/// `check_drc` reports in full: one set always gives one digest.
pub fn rules_digest(set: &DrcRuleSet) -> String {
    let mut digest = set.sha256_hex();
    digest.truncate(12);
    digest
}

/// A check that ran: what it found and the rules it applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedDrc {
    pub counts: DrcCounts,
    pub rules: CheckedRules,
}

/// The design rule check status of the board a set of files is made from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DrcStatus {
    /// No check ran on the board as it is now.
    #[default]
    NotChecked,
    Checked(CheckedDrc),
}

impl DrcStatus {
    /// The status word of the job file: `Clean`, `Failing` or `NotChecked`.
    pub fn word(&self) -> &'static str {
        match self {
            DrcStatus::NotChecked => "NotChecked",
            DrcStatus::Checked(checked) if checked.counts.is_clean() => "Clean",
            DrcStatus::Checked(_) => "Failing",
        }
    }

    /// Whether a check ran on the board as it is now and passed.
    pub fn is_clean(&self) -> bool {
        matches!(self, DrcStatus::Checked(checked) if checked.counts.is_clean())
    }

    /// The `DesignRuleCheck` object of the job file: the status, and for a
    /// check that ran its counts (the waived findings always among them),
    /// its rules' source and their digest.
    pub fn job_json(&self) -> Value {
        match self {
            DrcStatus::NotChecked => json!({ "Status": self.word() }),
            DrcStatus::Checked(CheckedDrc { counts, rules }) => json!({
                "Status": self.word(),
                "Errors": counts.errors,
                "Warnings": counts.warnings,
                "NotChecked": counts.not_checked,
                "Waived": counts.waived,
                "Rules": rules.source.as_str(),
                "RulesDigest": rules.digest,
            }),
        }
    }
}

#[cfg(test)]
#[path = "drc_status_tests.rs"]
mod tests;
