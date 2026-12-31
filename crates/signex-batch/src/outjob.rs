//! `outjob <project.snxprj> <job.snxout>`: an Export Job run without a window.
//!
//! The run is the app's Run of a job with nobody to ask (a command or an
//! agent's run): the plan is `OutputJob::run_plan`, the schematic outputs are
//! `signex_output::job`'s files over the scope the other subcommands use, the
//! board outputs (`gerber`, `nc_drill`, `test_points`, `ipc2581`, `odb`,
//! `pick_and_place`) are `signex_output::fab::build_files` over the project's
//! saved board, Validate (ERC, DRC when the run makes a board output, and the
//! BOM checks) is read by `validate_decision` with `headless`, so a policy
//! that asks stops, and Package places the files by the shared name rules. The
//! summary is the shared `JobReport`. A DRC rule that measures part bodies
//! reads the 3D models of the libraries the project declares (#3663).
//!
//! What it does not do: write the STEP model or the assembly PDF (`step`,
//! `assembly_pdf`), which are refused by name before anything is written;
//! clear a folder (the app's written-list is not here and the run deletes
//! nothing); keep a history record or touch the job file; write into a folder
//! that already holds files.
//!
//! Exit codes: 0 written and whole; 1 a refusal that wrote nothing (a kind
//! not written, Validate stopping, an output that cannot be made), or every
//! file written and an output incomplete or of a kind this build does not
//! know (`gaps.rs`, #4014); 2 a job with no enabled output, a job or
//! project that cannot be read (its board included), a target the run will not
//! write to, or a write that fails
//! part way (the files written stay, are listed, and the folder is said to be
//! left partly written; `--format json` adds `stopped`). Docs:
//! docs/BATCH_CLI.md, "outjob".

mod board_work;
mod package;
mod plan;
mod report;
mod validate;
mod work;

#[cfg(test)]
mod board_fixture;
#[cfg(test)]
mod folder_rule_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

use signex_types::output_job::{
    AT_VALIDATE, DrcStatus, JobReport, OutputGroup, ValidateDecision, ValidateOutcome,
    policy_stop_reason, stopped_text, validate_decision,
};

use crate::args::OutjobArgs;
use crate::clock::document_facts;
use crate::exit::ExitStatus;
use crate::files::ProjectFiles;
use crate::gaps::status_with_gaps;
use crate::outcome::Outcome;
use crate::project::ProjectRead;
use crate::scope::{channel_naming_refusal, refused, scope_from, stitch_notes};

/// Run `outjob` over the project and job `args` name, the project as `read`
/// read it.
pub(crate) fn run_outjob(
    args: &OutjobArgs,
    files: &dyn ProjectFiles,
    read: ProjectRead,
) -> Outcome {
    match execute(args, files, read) {
        Ok(outcome) | Err(outcome) => outcome,
    }
}

/// The run: `Ok` is the finished one, `Err` the outcome of a run that wrote
/// nothing (more).
fn execute(
    args: &OutjobArgs,
    files: &dyn ProjectFiles,
    read: ProjectRead,
) -> Result<Outcome, Outcome> {
    let facts = document_facts(files.unix_seconds());
    let date = facts.current_date.clone();
    let scope = scope_from(files, read, "Export Job", true, facts)?;
    let job = plan::load(files, &scope.project, args, &date)?;
    plan::refuse_unsupported(&job)?;

    let mut notes = scope.notes.clone();
    notes.extend(stitch_notes(&scope));
    if let Some(reason) = channel_naming_refusal(&scope) {
        return Err(refused(notes, format!("Export Job refused: {reason}")));
    }
    let board = board_work::load(files, &scope.project, &job, &mut notes)?;
    let work::Built {
        work,
        mut warnings,
        bom_errors,
        bom_warnings,
        gaps,
    } = work::build(files, &scope, &job, board.as_ref(), &mut notes)?;

    // The app runs DRC in Validate only for a run that makes a board output.
    let drc_board = board.as_ref().filter(|_| board_work::runs_drc(&job));
    let checks = match job.run.validate {
        true => Some(validate::run(
            files,
            &scope.project,
            &scope.sheets,
            drc_board,
            (bom_errors, bom_warnings),
            &mut notes,
        )),
        false => None,
    };
    if let Some(found) = &checks {
        let unsaid = validate::unsaid_lines(&found.lines, &notes);
        notes.extend(unsaid);
        let decision = validate_decision(
            job.run.on_errors,
            job.run.on_warnings,
            found.errors,
            found.warnings,
            true,
        );
        if decision != ValidateDecision::Continue {
            let reason = policy_stop_reason(&found.summary());
            notes.push(stopped_text(AT_VALIDATE, &reason));
            return Err(Outcome::refused(notes));
        }
    }

    // The board files state this run's own check, or not checked (#4259).
    let drc = checks
        .as_ref()
        .map_or(DrcStatus::NotChecked, ValidateOutcome::drc_status);
    let (made, drawing_warnings) =
        work::render(work, &drc).map_err(|reason| refused(notes.clone(), reason))?;
    warnings.extend(drawing_warnings);
    let groups: BTreeMap<String, OutputGroup> = job
        .run
        .plan
        .outputs
        .iter()
        .map(|output| (output.name.clone(), output.kind.group()))
        .collect();
    let report_of = |folder: &Path, outputs, zip, warnings| JobReport {
        job: job.path.display().to_string(),
        folder: folder.display().to_string(),
        variant: job.variant.clone(),
        outputs,
        skipped: job.run.plan.skipped.clone(),
        warnings,
        profile: job.run.profile.clone(),
        checks: checks.as_ref().map(ValidateOutcome::counts),
        zip,
        removed: Vec::new(),
        skipped_kinds: job.skipped_kinds.clone(),
    };
    // An output with a gap fails the run however many others are whole
    // (#4014). Said before the write, as `pdf` and `bom` say it: a write that
    // fails still exits 2.
    let gaps: Vec<&str> = gaps.iter().map(String::as_str).collect();
    let status = status_with_gaps(ExitStatus::Clean, &gaps, "Export Job", &mut notes);
    // Every enabled output is of a kind this build does not know: nothing to
    // write, so no folder is made (#4014).
    if job.run.plan.outputs.is_empty() {
        let report = report_of(&job.target, Vec::new(), None, warnings);
        return Ok(report::finished(args.format, &report, status, notes));
    }
    let packaged = match package::write(files, &job, &scope.project.dir, made, &groups) {
        Ok(packaged) => packaged,
        Err(failure) => {
            return Err(match failure.partial {
                Some(partial) => {
                    let report = report_of(&partial.folder, partial.outputs, None, warnings);
                    report::stopped_partly(args.format, &report, &failure.reason, notes)
                }
                None => {
                    let mut lines = notes;
                    lines.push(format!("signex-batch: {}", failure.reason));
                    Outcome::usage_with(lines)
                }
            });
        }
    };
    let report = report_of(&packaged.folder, packaged.outputs, packaged.zip, warnings);
    Ok(report::finished(args.format, &report, status, notes))
}
