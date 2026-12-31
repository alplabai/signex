//! Validate, the first step of a profile's run (mockup row 114): ERC over
//! the job's project, DRC over its board when the run makes a board output,
//! and the BOM checks of a BOM output. The checks are the ones `check_erc`
//! and `check_drc` run, captured in `update` and run off the UI thread. What
//! they found, [`ValidateOutcome`], is shared code in `signex_types`.

use std::path::Path;

use signex_types::check::CheckReport;
use signex_types::output_job::{CheckedRules, ValidateOutcome};

use crate::app::Signex;

type ErcJob = Box<dyn FnOnce() -> CheckReport + Send>;
type DrcJob = Box<dyn FnOnce() -> Result<CheckReport, String> + Send>;

/// The checks of one Validate, captured from memory.
pub(crate) struct ChecksJob {
    erc: Option<ErcJob>,
    /// The DRC and the rules it applies, which the files state (#4259).
    drc: Option<(DrcJob, CheckedRules)>,
    bom_errors: usize,
    bom_warnings: usize,
}

impl ChecksJob {
    /// Run the checks. Blocking: run it off the UI thread.
    pub(crate) fn run(self) -> ValidateOutcome {
        let mut outcome = ValidateOutcome::default();
        if let Some(erc) = self.erc {
            outcome.add("erc", "ERC", erc());
        }
        if let Some((drc, rules)) = self.drc {
            match drc() {
                Ok(report) => outcome.add_drc(report, rules),
                Err(why) => outcome.add_drc_failure(&why),
            }
        }
        outcome.add_bom(self.bom_errors, self.bom_warnings);
        outcome.finish();
        outcome
    }
}

impl Signex {
    /// The checks of a run whose outputs come from the open sheet `source`:
    /// ERC always, DRC when `board` (the project's board) is given, and the
    /// BOM checks' counts.
    pub(crate) fn validate_job(
        &self,
        source: &Path,
        board: Option<&Path>,
        bom: (usize, usize),
    ) -> ChecksJob {
        validate_job(self, source, board, bom)
    }
}

fn validate_job(
    app: &Signex,
    source: &Path,
    board: Option<&Path>,
    bom: (usize, usize),
) -> ChecksJob {
    let project = app.document_state.document_project(source);
    let erc: ErcJob = Box::new(app.erc_check_job(source, project));
    let drc = board.map(|board| {
        let project = app.document_state.board_project(board, None);
        let job: DrcJob = Box::new(app.drc_check_job(board, project));
        (job, app.document_state.checked_drc_rules_of(project))
    });
    ChecksJob {
        erc: Some(erc),
        drc,
        bom_errors: bom.0,
        bom_warnings: bom.1,
    }
}

#[cfg(test)]
#[path = "validate_tests.rs"]
mod tests;
