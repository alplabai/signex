//! What a run of a job reports: what Validate found ([`ValidateOutcome`])
//! and what the run wrote ([`JobReport`], the JSON answer of
//! `run_output_job`). Shared by the app and the headless runner so both say
//! the same thing.

use serde::Serialize;

use super::drc_status::{CheckedDrc, CheckedRules, DrcCounts, DrcStatus};
use crate::check::{CheckReport, Severity};

/// The most finding lines the Validate node's log keeps.
pub const MAX_VALIDATE_LINES: usize = 50;

/// The most lines the checks' `warnings` take in the log, all checks
/// together. With one "not listed" line per check (ERC, DRC) on top, the
/// warnings use at most 27 of the 50 lines, so at least 23 stay for the
/// findings (#3921).
pub const MAX_WARNING_LINES: usize = 25;

/// What Validate found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidateOutcome {
    pub errors: usize,
    pub warnings: usize,
    /// One line a finding or a check's warning, `ERC: ...`, `DRC: ...`, at most
    /// [`MAX_VALIDATE_LINES`] once [`ValidateOutcome::finish`] has run.
    pub lines: Vec<String>,
    /// Which checks found an error: `erc`, `drc`, `bom`.
    pub failing: Vec<&'static str>,
    /// The design rule check's own counts and rules (#4259), kept apart
    /// from the totals: the fabrication files state them. `None` when no
    /// DRC ran, or it could not run.
    pub drc: Option<CheckedDrc>,
    /// How many of `lines` are check warnings, against [`MAX_WARNING_LINES`].
    /// Private: only [`ValidateOutcome::add`] moves it, so the budget holds.
    warning_lines: usize,
}

impl ValidateOutcome {
    /// An outcome with `errors` errors, the `failing` checks and `lines`,
    /// no warning (a run whose checks did not finish, or a test's stand-in
    /// Validate).
    pub fn with_errors(errors: usize, failing: Vec<&'static str>, lines: Vec<String>) -> Self {
        Self {
            errors,
            failing,
            lines,
            ..Self::default()
        }
    }

    /// Add one check's report: a line a finding, errors and warnings
    /// counted, info left out. Each entry of the report's `warnings` (what
    /// the check could not do, such as a sheet it did not read) is an error
    /// too, its line ahead of the findings' (#3887): a check that did not
    /// cover the whole design does not pass. An entry also in `cautions` (a
    /// warning about the rules chosen) is a warning instead (#3919). The
    /// checks share [`MAX_WARNING_LINES`] warning lines; a check whose
    /// warnings do not all fit says how many are not listed in one line, so
    /// the findings keep their share of the cap (#3921). `id` joins
    /// `failing` when it found an error.
    pub fn add(&mut self, id: &'static str, check: &str, report: CheckReport) {
        let skipped = report.skipped_parts();
        let mut errors = skipped.iter().filter(|&&part| part).count();
        self.warnings += report.warnings.len() - errors;
        let room = MAX_WARNING_LINES.saturating_sub(self.warning_lines);
        let listed = report.warnings.len().min(room);
        for warning in &report.warnings[..listed] {
            self.lines.push(if warning.starts_with(check) {
                warning.clone()
            } else {
                format!("{check}: {warning}")
            });
        }
        self.warning_lines += listed;
        let more = report.warnings.len() - listed;
        if more > 0 {
            // The unlisted entries that fail the check are said, so the cut
            // never hides an error.
            let failing = skipped[listed..].iter().filter(|&&part| part).count();
            self.lines.push(format!(
                "{check}: {more} check warning(s) not listed, {failing} of them errors"
            ));
        }
        for finding in &report.findings {
            match finding.severity {
                Severity::Error => errors += 1,
                Severity::Warning => self.warnings += 1,
                Severity::Info => continue,
            }
            self.lines.push(format!("{check}: {}", finding.message));
        }
        if errors > 0 {
            self.failing.push(id);
        }
        self.errors += errors;
    }

    /// Add the design rule check's report, a check of the rules `rules`:
    /// as [`Self::add`] adds it, its own counts kept in [`Self::drc`].
    pub fn add_drc(&mut self, report: CheckReport, rules: CheckedRules) {
        let counts = DrcCounts::of(&report);
        self.add("drc", "DRC", report);
        self.drc = Some(CheckedDrc { counts, rules });
    }

    /// The status the files of this run state: its DRC's, else not checked.
    pub fn drc_status(&self) -> DrcStatus {
        self.drc
            .clone()
            .map_or(DrcStatus::NotChecked, DrcStatus::Checked)
    }

    /// The DRC check could not run: one error, said by its line.
    pub fn add_drc_failure(&mut self, why: &str) {
        self.errors += 1;
        self.failing.push("drc");
        self.lines
            .push(format!("DRC: the check could not run: {why}"));
    }

    /// The BOM checks' counts; nothing is added when both are 0.
    pub fn add_bom(&mut self, errors: usize, warnings: usize) {
        if errors == 0 && warnings == 0 {
            return;
        }
        self.errors += errors;
        self.warnings += warnings;
        if errors > 0 {
            self.failing.push("bom");
        }
        self.lines.push(format!(
            "BOM checks: {errors} error(s), {warnings} warning(s)"
        ));
    }

    /// Keep at most [`MAX_VALIDATE_LINES`] lines.
    pub fn finish(&mut self) {
        self.lines.truncate(MAX_VALIDATE_LINES);
    }

    /// The sentence a stopped run gives: which check found how many errors.
    pub fn summary(&self) -> String {
        let checks: Vec<String> = self
            .failing
            .iter()
            .map(|check| check.to_ascii_uppercase())
            .collect();
        format!(
            "{} found {} error(s) and {} warning(s)",
            if checks.is_empty() {
                "Validate".to_string()
            } else {
                checks.join(", ")
            },
            self.errors,
            self.warnings
        )
    }

    /// The counts a run's report carries.
    pub fn counts(&self) -> CheckCounts {
        CheckCounts {
            errors: self.errors,
            warnings: self.warnings,
        }
    }
}

/// The files one output wrote, by name in the folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WrittenOutput {
    pub name: String,
    pub files: Vec<String>,
}

/// What a run wrote: the JSON answer of `run_output_job` and
/// `export_sheet_png`, and the Messages lines.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct JobReport {
    /// The job file; empty for a PNG export.
    pub job: String,
    pub folder: String,
    pub variant: String,
    pub outputs: Vec<WrittenOutput>,
    /// Enabled outputs of a kind this Signex does not write.
    pub skipped: Vec<String>,
    pub warnings: Vec<String>,
    /// The run profile (mockup row 114), when the job has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// What Validate found, when the run validated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<CheckCounts>,
    /// The zip written beside the folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zip: Option<String>,
    /// Files Clear the folder deleted, as the run did not write them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    /// The outputs in `skipped` with their kinds, for a run that fills it
    /// (`signex-batch`, #4014); absent from the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped_kinds: Vec<SkippedOutput>,
}

/// An enabled output of a kind this Signex does not write: its name and the
/// kind the job file gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkippedOutput {
    pub name: String,
    pub kind: String,
}

/// The errors and warnings a run's Validate found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct CheckCounts {
    pub errors: usize,
    pub warnings: usize,
}

impl JobReport {
    /// How many files the run wrote.
    pub fn file_count(&self) -> usize {
        self.outputs.iter().map(|output| output.files.len()).sum()
    }
}

#[cfg(test)]
#[path = "run_report_tests.rs"]
mod tests;
