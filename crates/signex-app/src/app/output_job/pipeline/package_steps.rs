//! A run's package, step by step (DECISIONS, 2026-12-28): a worker lays it
//! out and builds the zip; the store writes it as one operation; a worker
//! keeps the list of written files; and only then, as a second operation
//! under a grant of its own, the store deletes the files of earlier runs.
//! Each step comes back as a message, and the update thread issues the next.

use std::sync::Arc;

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_io::{ClearOutputs, OutputsCleared, PackageWrite, PackageWritten};

use super::package::{Landed, Next, PackagePlan, Packaged, plan};
use super::package_work::{PackageWork, admit_package};
use super::refusals::{not_admitted, unfinished};
use super::start::{started_again, turned_away};
use super::{NodeState, RunMsg, RunStage};
use crate::app::core::ports::effect::{Effect, EffectResult};
use crate::app::path_op_jobs::run_blocking;
use crate::app::root_binding::run_effect;
use crate::app::running_exports::ExportHold;
use crate::app::{Message, Signex};

/// A step of a run's package that came back.
#[derive(Clone)]
pub struct PackageStep {
    step: Step,
    /// Passed from step to step, so a quit waits for the whole package.
    hold: ExportHold,
}

#[derive(Clone)]
enum Step {
    /// The package is laid out and its zip built.
    Planned(Box<PackageWrite>, Box<PackagePlan>),
    /// The store answered for the package.
    Written(Box<PackagePlan>, Result<Box<PackageWritten>, Translatable>),
    /// The list of written files is kept; the files of earlier runs are left.
    Listed(Box<Landed>),
    /// The store answered for those files.
    Cleared(Box<Landed>, Result<OutputsCleared, Translatable>),
}

impl std::fmt::Debug for PackageStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.step {
            Step::Planned(..) => "PackageStep(planned)",
            Step::Written(..) => "PackageStep(written)",
            Step::Listed(_) => "PackageStep(listed)",
            Step::Cleared(..) => "PackageStep(cleared)",
        })
    }
}

impl Signex {
    /// Write every made file off the UI thread.
    pub(super) fn package_job_run(&mut self, run: u64) -> Task<Message> {
        package_job_run(self, run)
    }

    /// The step `step` of the package of `run` came back: go on with it.
    pub(super) fn package_step(&mut self, run: u64, step: PackageStep) -> Task<Message> {
        package_step(self, run, step)
    }
}

/// What a finished `step` of `run` sends.
fn came_back(run: u64, step: Step, hold: ExportHold) -> RunMsg {
    let step = Arc::new(PackageStep { step, hold });
    RunMsg::PackageStep { run, step }
}

/// The end of the package of `run`.
fn ended(run: u64, result: Result<Packaged, Translatable>) -> RunMsg {
    let result = Arc::new(result);
    RunMsg::Packaged { run, result }
}

fn package_job_run(app: &mut Signex, run: u64) -> Task<Message> {
    let Some(job) = app.output_jobs().runs.get(run) else {
        return Task::none();
    };
    let admitted_now = match job.package_work {
        Some(_) => None,
        None => Some(admit_package(app, job)),
    };
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    job.stage = RunStage::Packaging;
    job.package = NodeState::Running;
    let files = std::mem::take(&mut job.built);
    let layout = job.layout.clone();
    let work = match job.package_work.take().or(admitted_now) {
        Some(Ok(work)) => work,
        Some(Err(why)) => return app.job_run_packaged(run, Err(why)),
        None => return Task::none(),
    };
    let (keys, refused) = (work.keys.clone(), work.clear.as_ref().err().cloned());
    job.package_work = Some(Ok(work));
    let hold = app.ui_state.running_exports.hold();
    Task::perform(
        async move {
            match run_blocking(move || plan(layout, keys, files, refused)).await {
                Ok((write, plan)) => {
                    let step = Step::Planned(Box::new(write), Box::new(plan));
                    came_back(run, step, hold)
                }
                Err(why) => ended(run, Err(unfinished(why))),
            }
        },
        Message::from,
    )
}

fn package_step(app: &mut Signex, run: u64, step: PackageStep) -> Task<Message> {
    let is_packaging =
        (app.output_jobs().runs.get(run)).is_some_and(|job| job.stage == RunStage::Packaging);
    if !is_packaging {
        return Task::none();
    }
    let PackageStep { step, hold } = step;
    match step {
        Step::Planned(write, plan) => write_package(app, run, write, plan, hold),
        Step::Written(plan, Ok(done)) => match plan.landed(*done) {
            Next::Ended(result) => app.job_run_packaged(run, result),
            Next::GoesOn(landed) => keep_list(run, landed, hold),
        },
        Step::Written(_, Err(why)) => {
            // The store was asked and its answer is lost.
            let is_unknown = why.id() == Some(ids::OUTPUT_JOB_PACKAGE_UNFINISHED);
            if let Some(job) = app.output_jobs_mut().runs.get_mut(run) {
                job.is_package_unknown = is_unknown;
            }
            app.job_run_packaged(run, Err(why))
        }
        Step::Listed(landed) => clear_outputs(app, run, landed, hold),
        Step::Cleared(landed, cleared) => {
            let result = match cleared {
                Ok(cleared) => landed.cleared(cleared),
                Err(why) => landed.stopped(why),
            };
            app.job_run_packaged(run, result)
        }
    }
}

/// Take the work of `run`: whoever takes it spends it or puts it back.
fn take_work(app: &mut Signex, run: u64) -> Result<PackageWork, Translatable> {
    let work = (app.output_jobs_mut().runs.get_mut(run)).and_then(|job| job.package_work.take());
    work.unwrap_or_else(|| Err(not_admitted(&"its admission is spent")))
}

/// Ask the store for the whole package.
fn write_package(
    app: &mut Signex,
    run: u64,
    write: Box<PackageWrite>,
    plan: Box<PackagePlan>,
    hold: ExportHold,
) -> Task<Message> {
    if let Some(started) = started_again(app, run) {
        return started;
    }
    if let Some(answered) = turned_away(app, run) {
        return answered;
    }
    let work = match take_work(app, run) {
        Ok(work) => work,
        Err(why) => return app.job_run_packaged(run, Err(why)),
    };
    let issued = match Effect::WritePackage(write).issue(&work.admitted) {
        Ok(issued) => issued,
        Err(refused) => return app.job_run_packaged(run, Err(not_admitted(&refused))),
    };
    let ports = Arc::clone(&work.ports);
    if let Some(job) = app.output_jobs_mut().runs.get_mut(run) {
        job.package_work = Some(Ok(work));
    }
    Task::perform(run_effect(Some(ports), issued), move |answer| {
        let done = package_answer(answer, &plan);
        came_back(run, Step::Written(plan, done), hold).into()
    })
}

/// Keep the list of written files, off the UI thread.
fn keep_list(run: u64, landed: Box<Landed>, hold: ExportHold) -> Task<Message> {
    let wrote = landed.clone();
    Task::perform(
        async move {
            match run_blocking(move || landed.keep_list()).await {
                Ok(Next::Ended(result)) => ended(run, result),
                Ok(Next::GoesOn(landed)) => came_back(run, Step::Listed(landed), hold),
                Err(why) => ended(run, wrote.stopped(unfinished(why))),
            }
        },
        Message::from,
    )
}

/// Delete the files of earlier runs, last, under the run's own grant.
fn clear_outputs(
    app: &mut Signex,
    run: u64,
    landed: Box<Landed>,
    hold: ExportHold,
) -> Task<Message> {
    let granted = take_work(app, run).and_then(|work| {
        let grant = work.clear?;
        let grant = grant.ok_or_else(|| not_admitted(&"it does not clear its folder"))?;
        let files = landed.old.clone();
        let stamp = grant.for_files(&files);
        let issued = Effect::ClearOutputs(ClearOutputs { files }).issue(&stamp);
        Ok((
            work.ports,
            issued.map_err(|refused| not_admitted(&refused))?,
        ))
    });
    let (ports, issued) = match granted {
        Ok(granted) => granted,
        Err(why) => return app.job_run_packaged(run, landed.stopped(why)),
    };
    Task::perform(run_effect(Some(ports), issued), move |answer| {
        came_back(run, Step::Cleared(landed, clear_answer(answer)), hold).into()
    })
}

/// The store's answer to a package. Without one it is not known what was
/// written, and the run says so.
pub(super) fn package_answer(
    answer: Result<EffectResult, String>,
    plan: &PackagePlan,
) -> Result<Box<PackageWritten>, Translatable> {
    match answer {
        Ok(EffectResult::PackageWritten(done)) => Ok(done),
        Ok(EffectResult::Unsupported(_)) => Err(plan.no_sink()),
        Ok(_) => Err(unfinished("the sink answered something else".into())),
        Err(why) => Err(unfinished(why)),
    }
}

/// The store's answer to a clear.
pub(super) fn clear_answer(
    answer: Result<EffectResult, String>,
) -> Result<OutputsCleared, Translatable> {
    match answer {
        Ok(EffectResult::OutputsCleared(cleared)) => Ok(cleared),
        Ok(_) => Err(unfinished("the sink answered something else".into())),
        Err(why) => Err(unfinished(why)),
    }
}
