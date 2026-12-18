//! The summary of a run: the shared [`JobReport`], as JSON (the answer the
//! app's `run_output_job` gives) or as text.

use std::path::Path;

use signex_types::output_job::{AT_PACKAGE, JobReport};

use crate::args::OutjobFormat;
use crate::exit::ExitStatus;
use crate::outcome::Outcome;

/// The finished run: the report on standard output, `notes` on standard
/// error, exit `status` (0, or 1 for an incomplete output).
pub(super) fn finished(
    format: OutjobFormat,
    report: &JobReport,
    status: ExitStatus,
    notes: Vec<String>,
) -> Outcome {
    let stdout = match format {
        OutjobFormat::Json => match serde_json::to_vec_pretty(report) {
            Ok(mut bytes) => {
                bytes.push(b'\n');
                bytes
            }
            Err(error) => return Outcome::usage(format!("cannot write the report: {error}")),
        },
        OutjobFormat::Text => text(report).into_bytes(),
    };
    Outcome {
        status,
        stdout,
        stderr: notes,
    }
}

/// A run that stopped in Package after it had written files (`report.outputs`):
/// exit 2, as a run that could not write is. `notes` and the reason go to
/// standard error with the files written and a line saying the folder is left
/// partly written; with `--format json`, standard output carries the
/// [`JobReport`] of what was written plus a `stopped` object, `{at, reason}`,
/// the words of the app's stopped run (`stopped_text` joins them). The run
/// deletes nothing.
pub(super) fn stopped_partly(
    format: OutjobFormat,
    report: &JobReport,
    reason: &str,
    mut notes: Vec<String>,
) -> Outcome {
    notes.push(format!("signex-batch: {reason}"));
    let folder = Path::new(&report.folder);
    let written: Vec<String> = report
        .outputs
        .iter()
        .flat_map(|output| output.files.iter())
        .map(|file| folder.join(file).display().to_string())
        .collect();
    notes.push(format!(
        "written before the run stopped ({}): {}",
        written.len(),
        written.join(", ")
    ));
    notes.push(format!(
        "the folder {} is left partly written; signex-batch deletes nothing",
        report.folder
    ));
    let stdout = match format {
        OutjobFormat::Json => match stopped_json(report, reason) {
            Ok(bytes) => bytes,
            Err(error) => {
                notes.push(format!("signex-batch: cannot write the report: {error}"));
                Vec::new()
            }
        },
        OutjobFormat::Text => Vec::new(),
    };
    Outcome {
        status: ExitStatus::Usage,
        stdout,
        stderr: notes,
    }
}

/// `report` as JSON with the `stopped` object added.
fn stopped_json(report: &JobReport, reason: &str) -> Result<Vec<u8>, serde_json::Error> {
    let mut body = serde_json::to_value(report)?;
    if let Some(map) = body.as_object_mut() {
        map.insert(
            "stopped".to_string(),
            serde_json::json!({ "at": AT_PACKAGE, "reason": reason }),
        );
    }
    let mut bytes = serde_json::to_vec_pretty(&body)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// The report as lines: what was written where, by output, then what
/// Validate found, what was left out and each warning.
fn text(report: &JobReport) -> String {
    let mut lines = vec![format!(
        "Export Job {}: wrote {} file(s) to {}",
        report.job,
        report.file_count(),
        report.folder
    )];
    lines.push(format!("variant: {}", report.variant));
    if let Some(profile) = &report.profile {
        lines.push(format!("profile: {profile}"));
    }
    for output in &report.outputs {
        lines.push(format!("  {}: {}", output.name, output.files.join(", ")));
    }
    if let Some(zip) = &report.zip {
        lines.push(format!("zip: {zip}"));
    }
    if let Some(checks) = &report.checks {
        lines.push(format!(
            "Validate: {} error(s), {} warning(s)",
            checks.errors, checks.warnings
        ));
    }
    for name in &report.skipped {
        lines.push(format!(
            "left out: output {name:?} is of a kind this Signex does not write"
        ));
    }
    for warning in &report.warnings {
        lines.push(format!("warning: {warning}"));
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}
