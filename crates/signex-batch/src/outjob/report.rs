//! The summary of a run: the shared [`JobReport`], as JSON (the answer the
//! app's `run_output_job` gives) or as text.

use signex_types::output_job::JobReport;

use crate::args::OutjobFormat;
use crate::exit::ExitStatus;
use crate::outcome::Outcome;

/// The finished run: the report on standard output, `notes` on standard
/// error, exit 0.
pub(super) fn finished(format: OutjobFormat, report: &JobReport, notes: Vec<String>) -> Outcome {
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
        status: ExitStatus::Clean,
        stdout,
        stderr: notes,
    }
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
