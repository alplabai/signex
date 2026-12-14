//! What a run of a job reports: what Validate found ([`ValidateOutcome`])
//! and what the run wrote ([`JobReport`], the JSON answer of
//! `run_output_job`). Shared by the app and the headless runner so both say
//! the same thing.

use serde::Serialize;

use crate::check::{CheckReport, Severity};

/// The most finding lines the Validate node's log keeps.
pub const MAX_VALIDATE_LINES: usize = 50;

/// The most lines one check's `warnings` take in the log: an ERC and a DRC
/// full of them still leave room for the findings (#3921).
const MAX_CHECK_WARNING_LINES: usize = 20;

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
}

impl ValidateOutcome {
    /// Add one check's report: a line a finding, errors and warnings
    /// counted, info left out. Each entry of the report's `warnings` (what
    /// the check could not do, such as a sheet it did not read) is an error
    /// too, its line ahead of the findings' (#3887): a check that did not
    /// cover the whole design does not pass. An entry also in `cautions` (a
    /// warning about the rules chosen) is a warning instead (#3919). At most
    /// `MAX_CHECK_WARNING_LINES` warning lines a check are listed, then one
    /// line says how many more, so the findings stay under the cap (#3921).
    /// `id` joins `failing` when it found an error.
    pub fn add(&mut self, id: &'static str, check: &str, report: CheckReport) {
        let mut errors = 0;
        let mut cautions: Vec<&String> = report.cautions.iter().collect();
        for warning in &report.warnings {
            match cautions.iter().position(|caution| *caution == warning) {
                Some(at) => {
                    cautions.swap_remove(at);
                    self.warnings += 1;
                }
                None => errors += 1,
            }
        }
        let listed = report.warnings.len().min(MAX_CHECK_WARNING_LINES);
        for warning in &report.warnings[..listed] {
            self.lines.push(if warning.starts_with(check) {
                warning.clone()
            } else {
                format!("{check}: {warning}")
            });
        }
        let more = report.warnings.len() - listed;
        if more > 0 {
            self.lines
                .push(format!("{check}: {more} more check warning(s) not listed"));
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
