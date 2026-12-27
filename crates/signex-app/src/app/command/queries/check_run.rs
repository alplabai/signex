//! What every on-demand check shares (#2199, decisions
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6798772157 and
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6817821301):
//! the run goes off the UI thread and is answered once it lands, as an edit
//! that waits for its reads is; the answer is numbered, kept
//! (`core::check_runs`) and compared with its `baseline`. `check_erc`,
//! `check_drc` and `check_requirements` differ only in what they check. See
//! `docs/CLI.md`, "Checks on demand".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::reply::reply_data;
use signex_types::check::CheckReport;

use super::text_operand;
use crate::app::agent::AgentMsg;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::DrcRunOutput;
use crate::app::handlers::pcb_drc_bodies::DrcLibraries;
use crate::app::state::{DrcAsker, DrcStart};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// A check request whose run is under way.
#[derive(Debug, Clone)]
pub struct CheckRequested {
    pub(crate) ticket: u64,
    pub(crate) command: AppCommandId,
    pub(crate) args: CommandArgs,
    /// Which check runs (`erc`, `drc`, `requirements`).
    pub(crate) check: &'static str,
    /// The document the request named.
    pub(crate) document: PathBuf,
    /// What the run checks, for its baseline: for ERC the project file or a
    /// loose sheet, for DRC the board file, for the requirements the
    /// project file.
    pub(crate) scope: PathBuf,
    pub(crate) baseline: Option<u64>,
    /// The board's DRC run a check of an open board began (#4093): what it
    /// found lands as the board's last run.
    pub(crate) drc_run: Option<u64>,
}

/// A finished check run: the request and what the run found.
#[derive(Debug, Clone)]
pub struct CheckFinished {
    pub(crate) request: CheckRequested,
    pub(crate) report: Arc<Result<CheckReport, String>>,
    /// The DRC run itself, for a request with a `drc_run`; `None` when the
    /// run failed.
    pub(crate) drc_run: Option<Arc<DrcRunOutput>>,
}

/// What a check run checks: the document named and the baseline scope.
pub(super) struct CheckTarget {
    pub(super) check: &'static str,
    pub(super) document: PathBuf,
    pub(super) scope: PathBuf,
}

impl Signex {
    /// Run `job` off the UI thread for `target`; the request is answered when
    /// it lands. Refused at once when `baseline` is not a run number.
    pub(super) fn start_check(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        target: CheckTarget,
        job: impl FnOnce() -> Result<CheckReport, String> + Send + 'static,
    ) -> (CommandOutcome, Task<Message>) {
        start_check(self, command, args, target, job)
    }

    /// [`Self::start_check`] of the open board `target` names, in the project
    /// `named`, begun as that board's DRC run (#4093): it lands as the
    /// board's last run unless a newer run begins before it lands.
    pub(super) fn start_drc_check(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        target: CheckTarget,
        named: Option<&Path>,
        libraries: DrcLibraries,
    ) -> (CommandOutcome, Task<Message>) {
        start_drc_check(self, command, args, target, (named, libraries))
    }

    /// The answer to a finished run: numbered, kept and compared with its
    /// baseline; refused when the run failed or its baseline is not kept.
    pub(crate) fn check_answer(&mut self, finished: &CheckFinished) -> CommandOutcome {
        check_answer(self, finished)
    }
}

/// What a check job hands back: the report, and the DRC run of a check that
/// began one.
type CheckOutput = (CheckReport, Option<DrcRunOutput>);

fn start_check(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    target: CheckTarget,
    job: impl FnOnce() -> Result<CheckReport, String> + Send + 'static,
) -> (CommandOutcome, Task<Message>) {
    let baseline = match baseline_operand(args) {
        Ok(baseline) => baseline,
        Err(refused) => return (refused, Task::none()),
    };
    let job = move || job().map(|report| (report, None::<DrcRunOutput>));
    start_check_run(app, command, args, (target, baseline, None), job)
}

fn start_drc_check(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    target: CheckTarget,
    (named, libraries): (Option<&Path>, DrcLibraries),
) -> (CommandOutcome, Task<Message>) {
    let baseline = match baseline_operand(args) {
        Ok(baseline) => baseline,
        Err(refused) => return (refused, Task::none()),
    };
    // Begun only once the request is taken, so a refused one leaves no run
    // in flight.
    let DrcStart { generation, setup } =
        app.document_state
            .start_drc(&target.document, named, DrcAsker::Check);
    app.refresh_panel_ctx();
    let project = app.document_state.board_project(&target.document, named);
    let job = app.drc_check_run_job_with(&target.document, project, setup, libraries);
    let job = move || job().map(|(report, run)| (report, Some(run)));
    start_check_run(
        app,
        command,
        args,
        (target, baseline, Some(generation)),
        job,
    )
}

fn start_check_run(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    (target, baseline, drc_run): (CheckTarget, Option<u64>, Option<u64>),
    job: impl FnOnce() -> Result<CheckOutput, String> + Send + 'static,
) -> (CommandOutcome, Task<Message>) {
    let edits = &mut app.document_state.agent_edits;
    edits.tickets += 1;
    edits.in_flight += 1;
    let ticket = edits.tickets;
    let request = CheckRequested {
        ticket,
        command: command.clone(),
        args: args.clone(),
        check: target.check,
        document: target.document,
        scope: target.scope,
        baseline,
        drc_run,
    };
    let task = Task::perform(
        async move {
            crate::io_ports::worker::run_job(job)
                .await
                .map_err(|error| format!("the check did not finish: {error}"))
                .and_then(|report| report)
        },
        move |output| {
            let (report, drc_run) = match output {
                Ok((report, run)) => (Ok(report), run.map(Arc::new)),
                Err(why) => (Err(why), None),
            };
            let finished = CheckFinished {
                request: request.clone(),
                report: Arc::new(report),
                drc_run,
            };
            Message::Agent(AgentMsg::CheckFinished(Box::new(finished)))
        },
    );
    (CommandOutcome::Deferred { ticket }, task)
}

fn check_answer(app: &mut Signex, finished: &CheckFinished) -> CommandOutcome {
    let request = &finished.request;
    let report = match finished.report.as_ref() {
        Ok(report) => report.clone(),
        Err(why) => return CommandOutcome::disabled(why.clone()),
    };
    let runs = &mut app.document_state.check_runs;
    let earlier = match request.baseline {
        Some(run) => match runs.baseline_of(run, request.check, &request.scope) {
            Ok(kept) => Some((run, kept.clone())),
            Err(why) => return CommandOutcome::disabled(why),
        },
        None => None,
    };
    let run = runs.record(request.check, &request.scope, report.kept_baseline());
    let report = CheckReport { run, ..report };
    // The newest run, for a design report from the last results (#2945).
    runs.keep_report(&request.scope, report.clone());
    let report = match earlier {
        Some((baseline, kept)) => report.compared_with(baseline, &kept),
        None => report,
    };
    match reply_data(&report) {
        Ok(value) => CommandOutcome::Answered(value),
        Err(why) => CommandOutcome::disabled(why),
    }
}

/// The run `baseline` names, if it was given; the refusal when it names none.
fn baseline_operand(args: &CommandArgs) -> Result<Option<u64>, CommandOutcome> {
    let Some(text) = text_operand(args, "baseline") else {
        return Ok(None);
    };
    text.trim().parse::<u64>().map(Some).map_err(|_| {
        CommandOutcome::disabled(format!(
            "`baseline` is the run number an earlier answer gave, not `{text}`"
        ))
    })
}
