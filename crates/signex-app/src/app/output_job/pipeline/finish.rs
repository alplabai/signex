//! The end of a run: Package off the UI thread, then the Summary (mockup row
//! 114, "Run complete" and "Step failed"): the run is timed, said in
//! Messages, kept in its job's history when it ran from the window, and
//! answered to the CLI or agent call that waits for it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_i18n::{RenderTranslatable, Translatable, ids};
use signex_types::output_job::{AT_PACKAGE, RunRecord, RunResult, RunTrigger, stopped_text};

use super::package::Packaged;
use super::package_work::admit_package;
use super::{JobRun, NodeState, RunMsg, RunStage, Stopped};
use crate::app::agent::WaitingCommand;
use crate::app::command::CommandOutcome;
use crate::app::handlers::document_files::{FileContent, FileWrite};
use crate::app::output_job::file::recorded_job;
use crate::app::output_job::write::JobReport;
use crate::app::{Message, Signex};

/// The name Messages gives a run.
const WHAT: &str = "Export Job";

/// `folder` relative to `base`, `/`-separated; the whole path when it is not
/// below `base`.
fn relative_text(folder: &Path, base: &Path) -> String {
    match folder.strip_prefix(base) {
        Ok(rest) => rest
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => folder.display().to_string(),
    }
}

/// The history record of an ended run.
fn record_of(run: &JobRun) -> RunRecord {
    let folder = Path::new(&run.report.folder);
    RunRecord {
        started: run.started.clone(),
        profile: run.profile.clone(),
        variant: run.variant.clone(),
        trigger: run.trigger,
        result: match run.stopped {
            Some(_) => RunResult::Stopped,
            None => RunResult::Complete,
        },
        outputs: count(run.report.outputs.len()),
        files: count(run.report.file_count()),
        warnings: count(run.report.warnings.len()),
        errors: count(run.checks.as_ref().map_or(0, |checks| checks.errors)),
        seconds: run.seconds,
        folder: relative_text(folder, &run.layout.job_dir),
        zip: run.report.zip.clone(),
        stopped_at: run.stopped.as_ref().map(|stopped| stopped.at.clone()),
        reason: run.stopped.as_ref().map(|stopped| stopped.reason.clone()),
        viewable: run.viewable.clone(),
        warning_lines: run.report.warnings.clone(),
        unknown: Default::default(),
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Signex {
    /// Write every made file off the UI thread.
    pub(super) fn package_job_run(&mut self, run: u64) -> Task<Message> {
        package_job_run(self, run)
    }

    /// Package landed: the run is complete, or nothing was written.
    pub(super) fn job_run_packaged(
        &mut self,
        run: u64,
        result: Result<Packaged, Translatable>,
    ) -> Task<Message> {
        job_run_packaged(self, run, result)
    }

    /// The run ended, complete or stopped: time it, say so, keep it in the
    /// history (a run from the window) and answer its caller.
    pub(super) fn end_job_run(&mut self, run: u64) -> Task<Message> {
        end_job_run(self, run)
    }

    /// A run that could not start: nothing was written.
    pub(crate) fn finish_unstarted_run(
        &mut self,
        job: PathBuf,
        trigger: RunTrigger,
        waiting: Option<WaitingCommand>,
        reason: String,
    ) -> Task<Message> {
        finish_unstarted_run(self, job, trigger, waiting, reason)
    }

    /// Messages, the notice card for a run the person started with no tab
    /// to show it, and the answer to a waiting call.
    fn say_run_ended(
        &mut self,
        job: PathBuf,
        trigger: RunTrigger,
        waiting: Option<WaitingCommand>,
        result: Result<JobReport, String>,
        wrote: Vec<String>,
    ) -> Task<Message> {
        say_run_ended(self, job, trigger, waiting, result, wrote)
    }

    /// Keep `record` in the history of `job`: in its open draft, and in the
    /// file, read, added to and written back off the UI thread with its
    /// comments kept (#3275). A draft with unsaved edits holds the record
    /// until Save writes both. While a save of the draft runs, the save
    /// after it writes the record: the file is written by one save at a
    /// time, so neither write reads as an outside change to the other. The
    /// write is a save of the job for the run's own subject.
    fn record_job_run(
        &mut self,
        job: &Path,
        record: RunRecord,
        asked_by: Subject,
    ) -> Task<Message> {
        record_job_run(self, job, record, asked_by)
    }
}

fn package_job_run(app: &mut Signex, run: u64) -> Task<Message> {
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    job.stage = RunStage::Packaging;
    job.package = NodeState::Running;
    let files = std::mem::take(&mut job.built);
    let layout = job.layout.clone();
    let at_close = job.admitted_at_close.take();
    let admitted = at_close.or_else(|| {
        let job = app.output_jobs().runs.get(run)?;
        Some(admit_package(app, job))
    });
    let work = match admitted {
        Some(Ok(work)) => work,
        Some(Err(why)) => return app.job_run_packaged(run, Err(why)),
        None => return Task::none(),
    };
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || work.write(&layout, files)),
        move |result| {
            let result = result
                .map_err(|why| {
                    Translatable::new(ids::OUTPUT_JOB_PACKAGE_UNFINISHED).arg("error", why)
                })
                .and_then(|packaged| packaged);
            Message::from(RunMsg::Packaged {
                run,
                result: Arc::new(result),
            })
        },
    )
}

fn job_run_packaged(
    app: &mut Signex,
    run: u64,
    result: Result<Packaged, Translatable>,
) -> Task<Message> {
    // The reason is kept in the run's history as text, in the language
    // of the run.
    let result = result.map_err(|why| why.render(&app.ui_state.i18n));
    let unfinished = result
        .as_ref()
        .ok()
        .and_then(|packaged| packaged.unfinished.as_ref())
        .map(|why| why.render(&app.ui_state.i18n));
    let warnings: Vec<String> = result.as_ref().map_or_else(
        |_| Vec::new(),
        |packaged| {
            let i18n = &app.ui_state.i18n;
            packaged
                .warnings
                .iter()
                .map(|why| why.render(i18n))
                .collect()
        },
    );
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    if job.stage != RunStage::Packaging {
        return Task::none();
    }
    match result {
        Ok(packaged) => {
            job.package = NodeState::Done;
            job.report.folder = packaged.folder.display().to_string();
            job.report.outputs = packaged.outputs;
            job.report.zip = packaged.zip;
            job.report.removed = packaged.removed;
            job.viewable = packaged.viewable;
            job.report.warnings.extend(warnings);
            // Stopped part-way: the report keeps what was written.
            if let Some(reason) = unfinished {
                job.package = NodeState::Failed;
                job.stopped = Some(Stopped {
                    at: AT_PACKAGE.to_string(),
                    reason,
                });
            }
        }
        Err(reason) => {
            job.package = NodeState::Failed;
            job.stopped = Some(Stopped {
                at: AT_PACKAGE.to_string(),
                reason,
            });
        }
    }
    app.end_job_run(run)
}

fn end_job_run(app: &mut Signex, run: u64) -> Task<Message> {
    let Some(job) = app.output_jobs_mut().runs.get_mut(run) else {
        return Task::none();
    };
    job.stage = RunStage::Done;
    job.seconds = count(job.started_at.elapsed().as_secs() as usize);
    let job_path = job.job.clone();
    let waiting = job.waiting.take();
    let trigger = job.trigger;
    let project = job.project;
    let record = record_of(job);
    let asked_by = job.asked_by.clone();
    // Only a finished run brings its outputs up to date: a run that stopped
    // part-way may have written only some files of an output.
    let current: Vec<String> = match job.stopped {
        None => job.report.outputs.iter().map(|o| o.name.clone()).collect(),
        Some(_) => Vec::new(),
    };
    let wrote: Vec<String> = job
        .report
        .outputs
        .iter()
        .flat_map(|o| o.files.iter().cloned())
        .collect();
    let result: Result<JobReport, String> = match &job.stopped {
        None => Ok(job.report.clone()),
        Some(stopped) => Err(stopped_text(&stopped.at, &stopped.reason)),
    };
    app.end_project_write(&job_path);
    app.note_job_outputs_written(&job_path, &current);
    app.show_run_end(&job_path, result.is_ok());
    let mut tasks = vec![app.release_when_unused(project)];
    if waiting.is_none() && trigger != RunTrigger::Command {
        tasks.push(app.record_job_run(&job_path, record, asked_by));
    }
    tasks.push(app.say_run_ended(job_path, trigger, waiting, result, wrote));
    Task::batch(tasks)
}

fn finish_unstarted_run(
    app: &mut Signex,
    job: PathBuf,
    trigger: RunTrigger,
    waiting: Option<WaitingCommand>,
    reason: String,
) -> Task<Message> {
    app.say_run_ended(job, trigger, waiting, Err(reason), Vec::new())
}

fn say_run_ended(
    app: &mut Signex,
    job: PathBuf,
    trigger: RunTrigger,
    waiting: Option<WaitingCommand>,
    result: Result<JobReport, String>,
    wrote: Vec<String>,
) -> Task<Message> {
    let by_person = matches!(trigger, RunTrigger::Manual | RunTrigger::Selected);
    // A run that stopped after writing some files names them, never says it
    // wrote nothing (no atomicity across a run's files; Hakan 2026-12-19).
    let partial = result
        .as_ref()
        .err()
        .filter(|_| !wrote.is_empty())
        .map(|reason| {
            Translatable::new(ids::NOTICE_OUTPUT_JOB_STOPPED_PART_WAY)
                .arg("job", job.display().to_string())
                .arg("files", wrote.join(", "))
                .arg("reason", reason.clone())
        });
    let card = waiting.is_none() && by_person && !app.has_output_job_tab(&job);
    match (&result, &partial) {
        (Ok(report), _) => super::super::run::log_report(WHAT, report),
        (Err(_), Some(partial)) if card => app.refuse_export(partial.clone()),
        (Err(reason), None) if card => app.refuse_output_job(&job, reason),
        (Err(_), Some(partial)) => crate::diagnostics::log_worded_warning(partial.render_en_us()),
        (Err(reason), None) => crate::diagnostics::log_warning(format!(
            "{WHAT} {} wrote nothing: {reason}",
            job.display()
        )),
    }
    let Some(waiting) = waiting else {
        return Task::none();
    };
    // Only a run that wrote its files reports them past a closed agent
    // gate (#3700); a run that wrote nothing, unstarted ones included,
    // is still turned away there.
    match (result, partial) {
        (Ok(report), _) => {
            let outcome = CommandOutcome::Answered(
                serde_json::to_value(&report).unwrap_or(serde_json::Value::Null),
            );
            app.finish_written_command(waiting, &job, move |_| outcome)
        }
        (Err(_), Some(partial)) => {
            let outcome = CommandOutcome::Disabled { reason: partial };
            app.finish_completed_command(waiting, &job, move |_| outcome)
        }
        (Err(reason), None) => {
            let outcome = super::super::operands::job_refusal(&job, reason);
            app.finish_completed_command(waiting, &job, move |_| outcome)
        }
    }
}

fn record_job_run(
    app: &mut Signex,
    job: &Path,
    record: RunRecord,
    asked_by: Subject,
) -> Task<Message> {
    // The job's run history is part of the document (ADR-0008 D7).
    app.document_state.note_document_changed(job);
    let dirty = app.document_state.is_document_dirty(job);
    if let Some(draft) = app.document_state.output_jobs.get_mut(job) {
        draft.record_run(record.clone());
        if dirty {
            return Task::none();
        }
        if let Some(slot) = app.output_jobs_mut().saves.get_mut(job)
            && slot.in_flight
        {
            slot.again.get_or_insert(asked_by);
            return Task::none();
        }
    }
    app.output_jobs_mut().begin_recording(job);
    let (path, reported) = (job.to_path_buf(), job.to_path_buf());
    app.begin_file_write(FileWrite {
        path: path.clone(),
        asked_by,
        content: FileContent::Edit(Box::new(move |found| recorded_job(&path, found, record))),
        done: Box::new(move |end| {
            Message::from(RunMsg::Recorded {
                job: reported,
                result: end.edited(),
            })
        }),
    })
}
