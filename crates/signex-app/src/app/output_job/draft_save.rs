//! The save of an Export Job's draft (#1299, #3749), written through the
//! document store for the subject that asked. One write of a job runs at a
//! time: an ask made meanwhile, or while a run record is added to the file,
//! is written after it. The core decides (`state/job_save.rs`).

use std::path::Path;

use iced::Task;
use signex_commands::admission::Subject;

use super::document::{JobDocMsg, SaveCalls};
use crate::app::agent::WaitingCommand;
use crate::app::handlers::dock::project_navigation::folder_moved_away;
use crate::app::handlers::document_files::{FileContent, FileWrite, run_file_save};
use crate::app::path_ops::PathOpId;
use crate::app::state::{
    AdmittedSave, DiskCheck, FileSaveAnswers, FileSaveRequest, JobSaveStep, JobSaveWrite, SaveStep,
    StoreAnswers, WaitedJobSave,
};
use crate::app::{Message, Signex};

/// Why a call that waits on a save is answered before the save ran.
const SAVED_LATER: &str = "the Export Job is changed in Signex but not saved yet: its file is \
     still being written or its folder is still being bound, and the save follows";

/// One ask to write a job's draft.
pub(super) struct DraftSave {
    /// Calls answered once the write lands.
    pub(super) waiting: Vec<WaitingCommand>,
    /// Replace the outside change the person was shown.
    pub(super) overwrite: bool,
    pub(super) asked_by: Subject,
    /// The save waited for another write: only a path operation asked before
    /// it holds it.
    pub(super) queued_before: Option<PathOpId>,
}

impl DraftSave {
    pub(super) fn asked_by(asked_by: Subject) -> Self {
        Self {
            waiting: Vec::new(),
            overwrite: false,
            asked_by,
            queued_before: None,
        }
    }

    /// The save `next` that waited for a write, with the calls that wait for
    /// it.
    pub(super) fn waited(next: WaitedJobSave, waiting: Vec<WaitingCommand>) -> Self {
        Self {
            waiting,
            overwrite: next.overwrite,
            ..Self::asked_by(next.asked_by)
        }
    }
}

impl Signex {
    /// Ctrl+S, Save All or a command's save of `job`: write its draft for
    /// `asked_by`; `Err` says why it did not begin.
    pub(crate) fn begin_output_job_save(
        &mut self,
        job: &Path,
        asked_by: Subject,
        queued_before: Option<PathOpId>,
    ) -> anyhow::Result<Task<Message>> {
        begin_output_job_save(self, job, asked_by, queued_before)
    }

    /// Write `job`'s draft as `save` asks; a refusal is a card, or the
    /// answer of the calls that wait on it.
    pub(super) fn write_job_draft_for(&mut self, job: &Path, save: DraftSave) -> Task<Message> {
        write_job_draft_for(self, job, save)
    }
}

fn begin_output_job_save(
    app: &mut Signex,
    job: &Path,
    asked_by: Subject,
    queued_before: Option<PathOpId>,
) -> anyhow::Result<Task<Message>> {
    let mut save = DraftSave {
        queued_before,
        ..DraftSave::asked_by(asked_by)
    };
    begin_draft_save(app, job, &mut save)
}

fn write_job_draft_for(app: &mut Signex, job: &Path, mut save: DraftSave) -> Task<Message> {
    let error = match begin_draft_save(app, job, &mut save) {
        Ok(task) => return task,
        Err(error) => error,
    };
    // A run asked for after this save does not start on the old file.
    if let Some(ui) = app.output_jobs_mut().tabs.get_mut(job) {
        ui.run_after_save = None;
    }
    if save.waiting.is_empty() {
        app.report_save_failure("Save failed", &error);
    }
    app.answer_job_write(job, save.waiting, &Err(format!("{error:#}")))
}

/// Begin the write `save` asks for. The calls it carries leave it once they
/// are answered or wait on a write; with `Err` they are still in it.
fn begin_draft_save(
    app: &mut Signex,
    job: &Path,
    save: &mut DraftSave,
) -> anyhow::Result<Task<Message>> {
    let request = FileSaveRequest {
        path: job.to_path_buf(),
        check: if save.overwrite {
            DiskCheck::Overwrite
        } else {
            DiskCheck::Compare
        },
        asked_by: save.asked_by.clone(),
        queued_before: save.queued_before,
    };
    let binds = &app.agent.journal_binds_running;
    let answers = FileSaveAnswers {
        store: StoreAnswers {
            has_store: app.effect_ports.is_some(),
            is_binding: &|project| binds.contains(&project),
        },
        moved_away: folder_moved_away(app, job).cloned(),
    };
    let step = match (app.document_state).plan_job_save(request, answers)? {
        JobSaveStep::NotOpen => {
            let none = Err("no open Export Job".to_string());
            return Ok(app.answer_job_write(job, std::mem::take(&mut save.waiting), &none));
        }
        JobSaveStep::Unwritable(why) => {
            app.refuse_output_job(job, &why);
            return Ok(app.answer_job_write(job, std::mem::take(&mut save.waiting), &Err(why)));
        }
        JobSaveStep::BehindOwnWrite => {
            let waiting = std::mem::take(&mut save.waiting);
            calls_of(app, job).queued.extend(waiting);
            return Ok(Task::none());
        }
        JobSaveStep::Store(step) => step,
    };
    let is_written = matches!(step, SaveStep::Write(_));
    let task = run_file_save(app, job, step, |write| job_write(job, write))?;
    let waiting = std::mem::take(&mut save.waiting);
    if is_written {
        calls_of(app, job).waiting.extend(waiting);
        return Ok(task);
    }
    let later = Err(SAVED_LATER.to_string());
    Ok(Task::batch([
        task,
        app.answer_job_write(job, waiting, &later),
    ]))
}

/// The calls that wait on the writes of `job`.
fn calls_of<'app>(app: &'app mut Signex, job: &Path) -> &'app mut SaveCalls {
    let calls = &mut app.output_jobs_mut().save_calls;
    calls.entry(job.to_path_buf()).or_default()
}

/// The planned `write` of the job at `path`, and who is told its end.
fn job_write(path: &Path, write: JobSaveWrite) -> (AdmittedSave, FileWrite) {
    let JobSaveWrite {
        save,
        job,
        bytes,
        hash,
        expect,
        hold,
    } = write;
    let path = path.to_path_buf();
    let write = FileWrite {
        path: path.clone(),
        asked_by: save.asked_by.clone(),
        content: FileContent::Bytes { bytes, expect },
        done: Box::new(move |end| {
            Message::from(JobDocMsg::Written {
                path,
                saved: Box::new(job),
                hash,
                result: end.result,
                hold: Some(hold),
            })
        }),
    };
    (save, write)
}
