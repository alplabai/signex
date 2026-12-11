//! ERC report exporter — plain text, CSV, JSON, HTML and PDF.
//!
//! The exporter formats violations the caller already has; it never runs ERC
//! (the same contract the netlist exporter keeps with its pre-derived
//! netlist). Rows mirror the Messages panel: same order, same content.

mod csv;
mod html;
mod json;
mod pdf;
pub mod report;
pub mod run_facts;
mod text;

#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod tests;

use thiserror::Error;

use crate::{ExportContext, Exporter};

/// Severity of one report row, ordered `Info < Warning < Error` so a minimum
/// severity filter is a plain comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum ErcReportSeverity {
    Info,
    Warning,
    Error,
}

impl ErcReportSeverity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Info => "Info",
            Self::Warning => "Warning",
            Self::Error => "Error",
        }
    }
}

/// One violation as it appears in the report.
#[derive(Debug, Clone, PartialEq)]
pub struct ErcReportRow {
    /// Identity of the sheet (its full path). Grouping keys on this, so two
    /// sheets that share a file name in different directories stay apart.
    pub sheet_key: String,
    /// Bare display name of the sheet (its file name).
    pub sheet_name: String,
    pub severity: ErcReportSeverity,
    pub rule: String,
    pub message: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ErcReportFormat {
    #[default]
    Text,
    Csv,
    /// Machine-readable, schema in `docs/ERC_REPORT.md`.
    Json,
    /// One self-contained page, inline CSS.
    Html,
    Pdf,
}

impl ErcReportFormat {
    /// By the chosen path's extension (any case): `.csv`, `.json`,
    /// `.html`/`.htm`, `.pdf`; text otherwise.
    pub fn from_output_path(path: &std::path::Path) -> Self {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "csv" => Self::Csv,
            "json" => Self::Json,
            "html" | "htm" => Self::Html,
            "pdf" => Self::Pdf,
            _ => Self::Text,
        }
    }
}

/// The rule set a report was produced under (#1085), so a result can be
/// reproduced: the profile the project was seeded from (if it records one)
/// and the hash of the rules actually applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErcReportRuleSet {
    pub profile_name: Option<String>,
    pub sha256: String,
    /// Where the rules came from, for the JSON `rule_set.rule_source`:
    /// `project`, `built_in_defaults`, `user_default`, `named_profile` or
    /// `edited_unsaved` (#3625, #3633, #3640). A closed set of names, so a static string. `None`
    /// writes no key.
    pub rule_source: Option<&'static str>,
    /// Why the built-in defaults ran (`signex_erc::rule_source`), for the
    /// JSON `rule_set.rule_source_note`. `None` writes no key.
    pub rule_source_note: Option<String>,
}

impl ErcReportRuleSet {
    /// `<profile> (sha256 <hash>)`, or `no profile` when none is recorded.
    pub(crate) fn summary(&self) -> String {
        let name = self.profile_name.as_deref().unwrap_or("no profile");
        format!("{name} (sha256 {})", self.sha256)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ErcReportOptions {
    pub format: ErcReportFormat,
    /// Rows below this severity are dropped. `None` keeps everything.
    pub min_severity: Option<ErcReportSeverity>,
    /// Gather rows by sheet (first-appearance order, row order preserved
    /// within a sheet). Text output also gets a heading per sheet.
    pub group_by_sheet: bool,
    /// The cached ERC results in Messages-panel order. `None` means ERC has
    /// never been run — the exporter refuses rather than emit an empty file.
    pub violations: Option<Vec<ErcReportRow>>,
    /// Written into the report header when present.
    pub rule_set: Option<ErcReportRuleSet>,
    /// Stored waivers, listed by the JSON, HTML and PDF forms.
    pub waivers: Vec<report::ErcReportWaiver>,
    /// The document changed after the run these rows came from; every form
    /// says so (JSON as `results_stale`).
    pub results_stale: bool,
}

/// The line every human-readable form carries when the results are stale.
pub const STALE_RESULTS_NOTICE: &str =
    "Results may be out of date: the sheet changed after the last ERC run.";

#[derive(Debug, Clone)]
pub struct ErcReportOutput {
    pub bytes: Vec<u8>,
    /// Rows written after filtering.
    pub row_count: usize,
}

#[derive(Debug, Error)]
pub enum ErcReportError {
    #[error("ERC has not been run — run ERC first, then export the report")]
    NeverRun,
    #[error("csv: {0}")]
    Csv(String),
    #[error("json: {0}")]
    Json(String),
    #[error("pdf: {0}")]
    Pdf(String),
}

pub struct ErcReportExporter;

impl Exporter for ErcReportExporter {
    type Options = ErcReportOptions;
    type Output = ErcReportOutput;
    type Error = ErcReportError;

    fn export(
        &self,
        _ctx: &ExportContext,
        opts: &Self::Options,
    ) -> Result<Self::Output, Self::Error> {
        let rows = select_rows(opts).ok_or(ErcReportError::NeverRun)?;
        let labels = sheet_labels(&rows);
        let bytes = match opts.format {
            ErcReportFormat::Text => text::emit(
                &rows,
                &labels,
                opts.group_by_sheet,
                opts.rule_set.as_ref(),
                opts.results_stale,
            ),
            ErcReportFormat::Csv => {
                csv::emit(&rows, &labels, opts.rule_set.as_ref(), opts.results_stale)?
            }
            ErcReportFormat::Json => json::emit(&report::build(&rows, opts))?,
            ErcReportFormat::Html => html::emit(&report::build(&rows, opts)),
            ErcReportFormat::Pdf => pdf::emit(&report::build(&rows, opts))?,
        };
        Ok(ErcReportOutput {
            bytes,
            row_count: rows.len(),
        })
    }
}

/// Filter by severity, then (optionally) gather by sheet.
fn select_rows(opts: &ErcReportOptions) -> Option<Vec<&ErcReportRow>> {
    let all = opts.violations.as_ref()?;
    let mut rows: Vec<&ErcReportRow> = all
        .iter()
        .filter(|r| opts.min_severity.is_none_or(|min| r.severity >= min))
        .collect();
    if opts.group_by_sheet {
        let mut order: Vec<&str> = Vec::new();
        for r in &rows {
            if !order.contains(&r.sheet_key.as_str()) {
                order.push(&r.sheet_key);
            }
        }
        // Stable sort keeps in-sheet order.
        rows.sort_by_key(|r| order.iter().position(|s| *s == r.sheet_key));
    }
    Some(rows)
}

/// Display name per row, parallel to `rows`. The bare file name is used unless
/// two different sheets share it, in which case the full sheet path is shown
/// so the reader can tell them apart.
fn sheet_labels(rows: &[&ErcReportRow]) -> Vec<String> {
    rows.iter()
        .map(|r| {
            let clash = rows
                .iter()
                .any(|o| o.sheet_name == r.sheet_name && o.sheet_key != r.sheet_key);
            if clash {
                r.sheet_key.clone()
            } else {
                r.sheet_name.clone()
            }
        })
        .collect()
}

pub(crate) const COLUMNS: [&str; 6] = ["Sheet", "Severity", "Rule", "Message", "X", "Y"];

pub(crate) fn coord(v: f64) -> String {
    format!("{v:.3}")
}
