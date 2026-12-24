//! The save of an Export Job's draft (#1299, #3749), written through the
//! document store for the subject that asked. One write of a job runs at a
//! time: an ask made meanwhile, or while a run record is added to the file,
//! is written after it (`SaveSlot`, `document.rs`).

use std::path::Path;

use iced::Task;
use signex_commands::admission::Subject;
use signex_types::output_job::{OutputJob, encode_output_job};

use super::document::JobDocMsg;
use crate::app::agent::WaitingCommand;
use crate::app::handlers::document_files::{FileContent, FileSave, FileWrite, SaveExpect};
use crate::app::path_ops::PathOpId;
use crate::app::{Message, Signex};
use crate::persist::ContentHash;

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
}

impl Signex {
    /// Ctrl+S, Save All or a command's save of `job`: write its draft for
    /// the subject this update runs for; `Err` says why it did not begin.
    pub(crate) fn save_output_job(&mut self, job: &Path) -> anyhow::Result<Task<Message>> {
        self.begin_output_job_save(job, self.command_subject(), None)
    }

    /// [`Self::save_output_job`] for `asked_by`.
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
    let Some(draft) = app.document_state.output_jobs.get(job).cloned() else {
        let none = Err("no open Export Job".to_string());
        return Ok(app.answer_job_write(job, std::mem::take(&mut save.waiting), &none));
    };
    let text = match encode_output_job(&draft) {
        Ok(text) => text,
        Err(why) => {
            let why = why.to_string();
            app.refuse_output_job(job, &why);
            return Ok(app.answer_job_write(job, std::mem::take(&mut save.waiting), &Err(why)));
        }
    };
    app.refuse_save_while_files_move(job, save.queued_before)?;
    if waits_for_a_write(app, job, save) {
        return Ok(Task::none());
    }
    let write = draft_write(app, job, save, draft, text);
    let begun = app.begin_file_save(write)?;
    let waiting = std::mem::take(&mut save.waiting);
    match begun {
        FileSave::Held(task) => {
            let later = Err(SAVED_LATER.to_string());
            Ok(Task::batch([
                task,
                app.answer_job_write(job, waiting, &later),
            ]))
        }
        FileSave::Begun(task) => {
            let slots = &mut app.output_jobs_mut().saves;
            let slot = slots.entry(job.to_path_buf()).or_default();
            slot.waiting.extend(waiting);
            slot.in_flight = true;
            Ok(task)
        }
    }
}

/// The write of `draft`, encoded as `text`, that `save` asks for.
fn draft_write(
    app: &mut Signex,
    job: &Path,
    save: &DraftSave,
    draft: OutputJob,
    text: String,
) -> FileWrite {
    let saves = &app.document_state.document_saves;
    let expect = match save.overwrite {
        true => (saves.seen_version(job)).map_or(SaveExpect::Recorded, SaveExpect::Seen),
        false => SaveExpect::Recorded,
    };
    let hash = ContentHash::of(text.as_bytes());
    let hold = app.document_state.autosave.hold_for_save();
    let path = job.to_path_buf();
    FileWrite {
        path: path.clone(),
        asked_by: save.asked_by.clone(),
        content: FileContent::Bytes {
            bytes: text.into_bytes(),
            expect,
        },
        done: Box::new(move |end| {
            Message::from(JobDocMsg::Written {
                path,
                saved: Box::new(draft),
                hash,
                result: end.result,
                hold: Some(hold),
            })
        }),
    }
}

/// Queue `save` behind the write of `job` that runs, or the run record being
/// added to its file: the app's own write, which the save waits for rather
/// than take it for an outside change. A write the store has not answered by
/// its deadline queues nothing more; the save is refused and says so.
fn waits_for_a_write(app: &mut Signex, job: &Path, save: &mut DraftSave) -> bool {
    let is_overdue = (app.document_state.document_saves).is_store_write_overdue(job);
    let jobs = app.output_jobs_mut();
    let is_saving = jobs.saves.get(job).is_some_and(|slot| slot.in_flight);
    if (!is_saving && !jobs.recording.contains_key(job)) || is_overdue {
        return false;
    }
    let slot = jobs.saves.entry(job.to_path_buf()).or_default();
    slot.queued.extend(std::mem::take(&mut save.waiting));
    match &mut slot.again {
        Some(held) => crate::persist::run_for_a_person(held, save.asked_by.clone()),
        None => slot.again = Some(save.asked_by.clone()),
    }
    slot.overwrite |= save.overwrite;
    true
}
