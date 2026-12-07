//! Validate, the first step of a profile's run: ERC over the project and the
//! BOM checks of the BOM outputs.
//!
//! The ERC is the one `signex-batch erc` runs (`erc::project_report`): the
//! project's stored rules, else the built-in defaults, as the app's Validate
//! reads them, in the shared check shape (`signex_erc::check::finding`). DRC
//! never runs here: the app runs it only for a board output, and a job with
//! one is refused before this (`plan::refuse_unsupported`).

use signex_types::check::CheckReport;
use signex_types::output_job::ValidateOutcome;

use crate::erc::project_report;
use crate::files::ProjectFiles;
use crate::project::{Project, load_sheets};

/// What the ERC and the BOM checks (`bom`: errors, warnings) found. The
/// ERC's own notes are added to `notes`.
pub(super) fn run(
    files: &dyn ProjectFiles,
    project: &Project,
    bom: (usize, usize),
    notes: &mut Vec<String>,
) -> ValidateOutcome {
    let set = load_sheets(files, project);
    let mut erc_notes = Vec::new();
    let report = project_report(files, project, &set, &mut erc_notes);
    let mut findings = Vec::new();
    for (path, list) in &report.by_path {
        let sheet = path.display().to_string();
        findings.extend(
            list.iter()
                .map(|violation| signex_erc::check::finding(violation, &sheet)),
        );
    }
    notes.extend(erc_notes.iter().cloned());
    let check = CheckReport::new("erc", findings, Vec::new(), Vec::new(), erc_notes);
    let mut outcome = ValidateOutcome::default();
    outcome.add("erc", "ERC", check);
    outcome.add_bom(bom.0, bom.1);
    outcome.finish();
    outcome
}
