//! The steps of a run after its start: Validate and the policy that reads
//! it (stop, ask, or go on), each output made in turn, then Package. A run
//! that stops, or is stopped, writes nothing.

use std::sync::Arc;

use iced::Task;
use signex_types::output_job::{
    AT_STOP, AT_VALIDATE, RunTrigger, STOPPED_BY_REQUEST, ValidateDecision, policy_stop_reason,
    question_stop_reason, validate_decision,
};

use super::{Built, NodeState, RunMsg, RunStage, Stopped, ValidateOutcome};
use crate::app::handlers::menu::export::job_outputs::JobWork;
use crate::app::{Message, Signex};

impl Signex {
    /// Run the checks of `run` off the UI thread.
    pub(super) fn start_job_validate(&mut self, run: u64) -> Task<Message> {
        start_job_validate(self, run)
    }

    /// Validate landed: stop, ask or go on, by the profile's policy. A run
    /// with no person to ask (a trigger, a command) stops where it would
    /// ask.
    pub(super) fn job_run_validated(
        &mut self,
        run: u64,
        outcome: ValidateOutcome,
    ) -> Task<Message> {
        job_run_validated(self, run, outcome)
    }

    /// The person answered the question Validate raised.
    pub(crate) fn answer_job_run(&mut self, run: u64, go_on: bool) -> Task<Message> {
        answer_job_run(self, run, go_on)
    }

    /// Make the next output that has not started off the UI thread, or
    /// package the run when every output is made.
    pub(super) fn generate_next_output(&mut self, run: u64) -> Task<Message> {
        generate_next_output(self, run)
    }

    /// One output was made: light its node and make the next; a failed one
    /// stops the run with nothing written.
    pub(super) fn job_output_built(
        &mut self,
        run: u64,
        node: usize,
        result: Result<Built, String>,
    ) -> Task<Message> {
        job_output_built(self, run, node, result)
    }

    /// Stop `run` where it is: nothing more is made and nothing is written.
    pub(crate) fn stop_job_run(&mut self, run: u64, at: &str, reason: String) -> Task<Message> {
        stop_job_run(self, run, at, reason)
    }

    /// Stop (the toolbar's Stop, `stop_output_job`): the run of `job` going
    /// now ends; a package already writing finishes its files.
    pub(crate) fn stop_job_run_of(&mut self, job: &std::path::Path) -> Task<Message> {
        stop_job_run_of(self, job)
    }
}

fn start_job_validate(app: &mut Signex, run: u64) -> Task<Message> {
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    let Some(checks) = job.checks_job.take() else {
        return app.generate_next_output(run);
    };
    if let Some(node) = job.validate.as_mut() {
        node.state = NodeState::Running;
    }
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || checks.run()),
        move |outcome| {
            let outcome = outcome.unwrap_or_else(|why| {
                ValidateOutcome::with_errors(
                    1,
                    vec!["validate"],
                    vec![format!("the checks did not finish: {why}")],
                )
            });
            Message::from(RunMsg::Validated {
                run,
                outcome: Arc::new(outcome),
            })
        },
    )
}

fn job_run_validated(app: &mut Signex, run: u64, outcome: ValidateOutcome) -> Task<Message> {
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    if job.stage != RunStage::Validating {
        return Task::none();
    }
    let can_ask = job.waiting.is_none() && job.trigger == RunTrigger::Manual;
    if let Some(node) = job.validate.as_mut() {
        node.state = if outcome.errors > 0 {
            NodeState::Failed
        } else if outcome.warnings > 0 {
            NodeState::Warning
        } else {
            NodeState::Done
        };
        node.log = outcome.lines.clone();
    }
    let summary = outcome.summary();
    let decision = validate_decision(
        job.on_errors,
        job.on_warnings,
        outcome.errors,
        outcome.warnings,
        !can_ask,
    );
    job.report.checks = Some(outcome.counts());
    job.checks = Some(outcome);
    match decision {
        ValidateDecision::Ask => {
            job.stage = RunStage::Asking;
            let project = job.project;
            app.release_when_unused(project)
        }
        ValidateDecision::Stop => app.stop_job_run(run, AT_VALIDATE, policy_stop_reason(&summary)),
        ValidateDecision::Continue => app.generate_next_output(run),
    }
}

fn answer_job_run(app: &mut Signex, run: u64, go_on: bool) -> Task<Message> {
    let Some(job) = app.output_jobs().runs.get(run) else {
        return Task::none();
    };
    if job.stage != RunStage::Asking {
        return Task::none();
    }
    if go_on {
        return app.generate_next_output(run);
    }
    let summary = job
        .checks
        .as_ref()
        .map(ValidateOutcome::summary)
        .unwrap_or_default();
    app.stop_job_run(run, AT_VALIDATE, question_stop_reason(&summary))
}

/// `work`, its board files stating the design rule check of the run's own
/// Validate (`checks`) when it validated, over the board's last check
/// (#4259); a DRC that could not run states not checked.
fn with_validated_drc(mut work: JobWork, checks: Option<&ValidateOutcome>) -> JobWork {
    if let (JobWork::Board { job, .. }, Some(checks)) = (&mut work, checks) {
        job.drc = checks.drc_status();
    }
    work
}

fn generate_next_output(app: &mut Signex, run: u64) -> Task<Message> {
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    job.stage = RunStage::Generating;
    let next = job.work.iter().position(Option::is_some);
    let Some(node) = next else {
        return app.package_job_run(run);
    };
    let Some(work) = job.work[node].take() else {
        return Task::none();
    };
    let work = with_validated_drc(work, job.checks.as_ref());
    if let Some(flow) = job.nodes.get_mut(node) {
        flow.state = NodeState::Running;
    }
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || work.render()),
        move |result| {
            let result = result
                .map_err(|why| format!("the output did not finish: {why}"))
                .and_then(|made| made)
                .map(|(files, warnings)| Built { files, warnings });
            Message::from(RunMsg::OutputBuilt {
                run,
                node,
                result: Arc::new(result),
            })
        },
    )
}

fn job_output_built(
    app: &mut Signex,
    run: u64,
    node: usize,
    result: Result<Built, String>,
) -> Task<Message> {
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    if job.stage != RunStage::Generating {
        return Task::none();
    }
    let Some(flow) = job.nodes.get_mut(node) else {
        return Task::none();
    };
    match result {
        Ok(built) => {
            flow.files = built.files.len();
            flow.state = match built.warnings.is_empty() {
                true => NodeState::Done,
                false => NodeState::Warning,
            };
            flow.log = built.warnings.clone();
            job.report.warnings.extend(built.warnings);
            job.built.extend(built.files);
            app.generate_next_output(run)
        }
        Err(reason) => {
            flow.state = NodeState::Failed;
            flow.log = vec![reason.clone()];
            let at = flow.name.clone();
            app.stop_job_run(run, &at, reason)
        }
    }
}

fn stop_job_run(app: &mut Signex, run: u64, at: &str, reason: String) -> Task<Message> {
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    if !job.is_running() {
        return Task::none();
    }
    job.stopped = Some(Stopped {
        at: at.to_string(),
        reason,
    });
    job.work.clear();
    job.built.clear();
    job.checks_job = None;
    // A stopped run writes nothing, so it keeps no stamp either.
    job.package_work = None;
    for node in &mut job.nodes {
        if matches!(node.state, NodeState::Pending | NodeState::Running) {
            node.state = NodeState::Pending;
        }
    }
    app.end_job_run(run)
}

fn stop_job_run_of(app: &mut Signex, job: &std::path::Path) -> Task<Message> {
    let Some(run) = app.output_jobs().runs.running(job) else {
        return Task::none();
    };
    if run.stage == RunStage::Packaging {
        return Task::none();
    }
    let id = run.id;
    app.stop_job_run(id, AT_STOP, STOPPED_BY_REQUEST.to_string())
}

#[cfg(test)]
#[path = "validated_drc_tests.rs"]
mod validated_drc_tests;
