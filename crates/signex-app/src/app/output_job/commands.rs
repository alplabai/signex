//! The catalog commands of the Export Job tab (#1299, mockup row 114): every
//! action of the tab is a command a CLI or an agent runs with operands and
//! is answered as JSON. The core plans the edits (`state/commands/jobs.rs`)
//! and [`run_job_edit`] runs them: a job open in a tab is edited as its draft
//! (marked unsaved, as the tab's own edits are); any other job file is read,
//! edited and written back off the UI thread. Rules: docs/OUTPUT_JOBS.md,
//! "Commands".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n_ids::Translatable;
use signex_types::output_job::{OutputJob, encode_output_job};

use super::JobDocMsg;
use super::operands::{job_refusal, path_operand, text_operand};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::document_files::{FileContent, FileWrite, SaveExpect};
use crate::app::output_job::file::{edited_job, read_output_job};
use crate::app::state::EditedJob;
use crate::app::state::commands::job_edits::JobEdit;
use crate::app::state::commands::jobs::{JobPlan, written_job_answer};
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::keymap::AppCommandId;
use crate::persist::{DiskDrift, SaveOutcome};

type Ran = (CommandOutcome, Task<Message>);

/// The job operand, checked: a `.snxout` file in an open project's folder.
fn job_operand(app: &Signex, args: &CommandArgs) -> Result<PathBuf, Translatable> {
    app.document_state.named_job(args.operand_values())
}

fn disabled(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

fn refused(job: &Path, why: impl Into<String>) -> Ran {
    (job_refusal(job, why), Task::none())
}

impl Signex {
    /// A command's read or write of a job file landed: answer it.
    pub(crate) fn job_command_done(
        &mut self,
        job: PathBuf,
        waiting: crate::app::agent::WaitingCommand,
        result: Result<Value, String>,
    ) -> Task<Message> {
        job_command_done(self, job, waiting, result)
    }

    /// `read_output_job`'s answer for a held job: its content and its run.
    fn job_answer(&self, job: &Path, content: &OutputJob) -> Value {
        job_answer(self, job, content)
    }
}

/// Run the edit of a job the core planned (`state/commands/jobs.rs`): on the
/// job's draft when one is held, else on its file, read and written off the
/// UI thread.
pub(crate) fn run_job_edit(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    plan: JobPlan,
) -> Ran {
    let JobPlan { job, edit } = plan;
    match edit_held_job(app, &job, edit) {
        Ok(Ok(edited)) => match app.document_state.held_job_answer(&job, edited.answer) {
            Ok(answer) => (CommandOutcome::Answered(answer), Task::none()),
            Err(why) => refused(&job, why),
        },
        Ok(Err(why)) => refused(&job, why),
        Err(edit) => edit_job_file(app, command, args, job, edit),
    }
}

/// Edit the held draft of `job` (`state/job_drafts.rs`), for a command and for
/// the tab: a refusal is named in Messages.
pub(super) fn edit_held_job<T, E>(
    app: &mut Signex,
    job: &Path,
    edit: E,
) -> Result<Result<EditedJob<T>, String>, E>
where
    E: FnOnce(&mut OutputJob) -> Result<T, String>,
{
    let ended = app.document_state.edit_output_job(job, edit)?;
    if let Err(why) = &ended {
        crate::diagnostics::log_warning(format!("Export Job {}: {why}", job.display()));
    }
    Ok(ended)
}

/// Apply `edit` to the file of `job`, which no draft holds.
fn edit_job_file(
    app: &mut Signex,
    id: &AppCommandId,
    args: &CommandArgs,
    job: PathBuf,
    edit: JobEdit,
) -> Ran {
    let waiting = app.wait_for_command(id, args);
    let ticket = waiting.ticket;
    let path = job.clone();
    // What the edit answers, told once its write landed.
    let (told, added) = std::sync::mpsc::channel();
    let write = FileWrite {
        path: job.clone(),
        asked_by: app.command_subject(),
        content: FileContent::Edit(Box::new(move |found| {
            let (answer, bytes) = edited_job(&path, found, edit)?;
            told.send(answer).ignore("the call was dropped");
            Ok(bytes)
        })),
        done: Box::new(move |end| {
            let result = end.landed().and_then(|()| {
                let added = added.try_recv().unwrap_or(Value::Null);
                written_job_answer(&job, added)
            });
            command_done(job, waiting, result)
        }),
    };
    (
        CommandOutcome::Deferred { ticket },
        app.begin_file_write(write),
    )
}

fn command_done(
    job: PathBuf,
    waiting: crate::app::agent::WaitingCommand,
    result: Result<Value, String>,
) -> Message {
    Message::from(JobDocMsg::CommandDone {
        job,
        waiting: Box::new(waiting),
        result,
    })
}

fn job_command_done(
    app: &mut Signex,
    job: PathBuf,
    waiting: crate::app::agent::WaitingCommand,
    result: Result<Value, String>,
) -> Task<Message> {
    let outcome = match result {
        Ok(answer) => CommandOutcome::Answered(answer),
        Err(why) => job_refusal(&job, why),
    };
    app.finish_completed_command(waiting, &job, move |_| outcome)
}

fn job_answer(app: &Signex, job: &Path, content: &OutputJob) -> Value {
    let mut answer = serde_json::to_value(content).unwrap_or(Value::Null);
    answer["job"] = Value::String(job.display().to_string());
    answer["unsaved"] = Value::Bool(app.document_state.is_document_dirty(job));
    if let Some(run) = app.output_jobs().runs.latest(job) {
        let nodes: Vec<Value> = run
            .nodes
            .iter()
            .map(|node| {
                json!({
                    "name": node.name,
                    "kind": node.kind.id(),
                    "state": format!("{:?}", node.state).to_ascii_lowercase(),
                    "files": node.files,
                })
            })
            .collect();
        answer["run"] = json!({
            "stage": format!("{:?}", run.stage).to_ascii_lowercase(),
            "profile": run.profile,
            "variant": run.variant,
            "started": run.started,
            "nodes": nodes,
            "stopped": run.stopped.as_ref().map(|s| json!({"at": s.at, "reason": s.reason})),
        });
    }
    answer
}

/// `new_output_job [path=<job.snxout>]`: with a path, an empty job file is
/// written there (refused over an existing file); without, the palette's
/// row opens a new job in its tab.
pub(crate) fn new_output_job(app: &mut Signex, args: &CommandArgs) -> Ran {
    if path_operand(args).is_none() {
        return (
            CommandOutcome::Ran,
            app.list_project_jobs(super::ListPurpose::New),
        );
    }
    let job = match job_operand(app, args) {
        Ok(job) => job,
        Err(reason) => return disabled(reason),
    };
    let Ok(id) = AppCommandId::new("new_output_job") else {
        return refused(&job, "not a catalog command");
    };
    let text = match encode_output_job(&OutputJob::default()) {
        Ok(text) => text,
        Err(why) => return refused(&job, why.to_string()),
    };
    let waiting = app.wait_for_command(&id, args);
    let ticket = waiting.ticket;
    let write = FileWrite {
        path: job.clone(),
        asked_by: app.command_subject(),
        content: FileContent::Bytes {
            bytes: text.into_bytes(),
            // Nothing there: a file is never replaced (#3750).
            expect: SaveExpect::Seen(None),
        },
        done: Box::new(move |end| {
            let result = match &end.result {
                Ok(SaveOutcome::DiskChanged(DiskDrift::Changed)) => {
                    Err(format!("{} exists already", job.display()))
                }
                _ => (end.landed())
                    .map(|()| json!({"job": job.display().to_string(), "created": true})),
            };
            command_done(job, waiting, result)
        }),
    };
    (
        CommandOutcome::Deferred { ticket },
        app.begin_file_write(write),
    )
}

/// `open_output_job [path=<job.snxout>]`: the job in its tab, or without a
/// path the project's job (View ▸ Panels ▸ Export Jobs).
pub(crate) fn open_output_job(app: &mut Signex, args: &CommandArgs) -> Ran {
    if path_operand(args).is_none() {
        return (CommandOutcome::Ran, app.open_project_output_job());
    }
    match job_operand(app, args) {
        Ok(job) => {
            let answer = json!({"job": job.display().to_string(), "opened": true});
            let task = app.open_output_job_tab(job);
            (CommandOutcome::Answered(answer), task)
        }
        Err(reason) => disabled(reason),
    }
}

/// `read_output_job path=<job.snxout>`: the job's outputs, profiles and
/// history, and its run this session, as JSON.
pub(crate) fn read_output_job_command(app: &mut Signex, args: &CommandArgs) -> Ran {
    let job = match job_operand(app, args) {
        Ok(job) => job,
        Err(reason) => return disabled(reason),
    };
    if let Some(draft) = app.document_state.output_jobs.get(&job) {
        let answer = app.job_answer(&job, draft);
        return (CommandOutcome::Answered(answer), Task::none());
    }
    let Ok(id) = AppCommandId::new("read_output_job") else {
        return refused(&job, "not a catalog command");
    };
    let run = app
        .output_jobs()
        .runs
        .latest(&job)
        .map(|_| app.job_answer(&job, &OutputJob::default())["run"].clone());
    let waiting = app.wait_for_command(&id, args);
    let ticket = waiting.ticket;
    let path = job.clone();
    let task = Task::perform(
        crate::app::path_op_jobs::run_blocking(move || {
            let content = read_output_job(&path).map_err(|e| e.to_string())?;
            let mut answer = serde_json::to_value(&content).map_err(|e| e.to_string())?;
            answer["job"] = Value::String(path.display().to_string());
            answer["unsaved"] = Value::Bool(false);
            if let Some(run) = run {
                answer["run"] = run;
            }
            Ok(answer)
        }),
        move |result| {
            Message::from(JobDocMsg::CommandDone {
                job,
                waiting: Box::new(waiting),
                result: result.and_then(|done| done),
            })
        },
    );
    (CommandOutcome::Deferred { ticket }, task)
}

/// `stop_output_job path=`: the run of the job going now stops; nothing of
/// it is written.
pub(crate) fn stop_output_job(app: &mut Signex, args: &CommandArgs) -> Ran {
    let job = match job_operand(app, args) {
        Ok(job) => job,
        Err(reason) => return disabled(reason),
    };
    if app.output_jobs().runs.running(&job).is_none() {
        return refused(&job, "no run of this job is going");
    }
    let task = app.stop_job_run_of(&job);
    let answer = json!({"job": job.display().to_string(), "stopped": true});
    (CommandOutcome::Answered(answer), task)
}

/// `view_output_job_run path= [run=<n>]`: the files the run wrote that the
/// Gerber Viewer reads open on its tab (mockup row 193b); `run` is the
/// history row, 0 the newest, else this session's last run.
pub(crate) fn view_output_job_run(app: &mut Signex, args: &CommandArgs) -> Ran {
    let job = match job_operand(app, args) {
        Ok(job) => job,
        Err(reason) => return disabled(reason),
    };
    let row = match text_operand(args, "run").map(str::trim) {
        None => None,
        Some(text) => match text.parse::<usize>() {
            Ok(row) => Some(row),
            Err(_) => return refused(&job, format!("`run` is a history row number, not `{text}`")),
        },
    };
    let Some(place) = app.job_run_place(&job, row) else {
        return refused(
            &job,
            "the job has no run to view; open it in its tab to read its history",
        );
    };
    if !place.complete || place.viewable.is_empty() {
        return refused(&job, "that run wrote no Gerber or drill file");
    }
    let files: Vec<String> = place
        .viewable
        .iter()
        .map(|file| place.folder.join(file).display().to_string())
        .collect();
    let task = app.view_job_run_in_gerber(&job, row);
    let answer = json!({"job": job.display().to_string(), "files": files});
    (CommandOutcome::Answered(answer), task)
}
