//! The save of an Export Job (ADR-0006) as one core operation of
//! [`DocumentState`], as `sheet_save.rs` is for a sheet. What waits behind a
//! job's own write is `output_job_saves.rs`. The app side is
//! `output_job/draft_save.rs`. A save writes the job; it never runs it.

use std::ops::ControlFlow;

use anyhow::{Result, anyhow};
use signex_types::output_job::{OutputJob, encode_output_job};

use super::DocumentState;
use super::save_plan::{AdmittedSave, DiskCheck, SaveExpect};
use super::save_step::{FileSaveAnswers, FileSaveRequest, SaveStep};
use crate::autosave::SaveHold;
use crate::persist::ContentHash;

/// What the save of a job does next. The calls that wait on it are told by
/// it: at once, unless it is written or stands behind the job's own write.
pub(crate) enum JobSaveStep {
    /// No draft of the job is held.
    NotOpen,
    /// The job cannot be written as it is, and why.
    Unwritable(String),
    /// Written again once the write of the job, or of a run record in its
    /// file, ended; its calls wait for that.
    BehindOwnWrite,
    /// The store's step. One that is not [`SaveStep::Write`] is asked again
    /// by itself, and its calls are not kept waiting.
    Store(SaveStep<JobSaveWrite>),
}

/// The write of an Export Job.
pub(crate) struct JobSaveWrite {
    pub(crate) save: AdmittedSave,
    /// The job as it is written: what the file holds once it landed.
    pub(crate) job: OutputJob,
    pub(crate) bytes: Vec<u8>,
    pub(crate) hash: ContentHash,
    pub(crate) expect: SaveExpect,
    /// Keeps a quit waiting until the landed save dropped its recovery copy.
    pub(crate) hold: SaveHold,
}

impl DocumentState {
    /// The next step of the job save `request`. In this order: whether the
    /// job is held and can be written; what refuses a start; the job's own
    /// write, which it waits for; the store. A save that is written is noted,
    /// and the next one waits for it; one that waits for the store is not.
    pub(crate) fn plan_job_save(
        &mut self,
        request: FileSaveRequest,
        answers: FileSaveAnswers<'_>,
    ) -> Result<JobSaveStep> {
        let Some(job) = self.output_jobs.get(&request.path).cloned() else {
            return Ok(JobSaveStep::NotOpen);
        };
        let text = match encode_output_job(&job) {
            Ok(text) => text,
            Err(why) => return Ok(JobSaveStep::Unwritable(why.to_string())),
        };
        (self.may_file_save_start(&request, answers.moved_away.as_ref()))
            .map_err(|why| anyhow!(why.save_line(&request.path)))?;
        let FileSaveRequest {
            path,
            check,
            asked_by,
            queued_before: _,
        } = request;
        if self.queue_output_job_save(&path, &asked_by, check == DiskCheck::Overwrite) {
            return Ok(JobSaveStep::BehindOwnWrite);
        }

        let expect = self.save_expectation(check, &path, false);
        let save = match self.save_to_store(&path, None, asked_by, answers.store)? {
            ControlFlow::Continue(save) => save,
            ControlFlow::Break(step) => return Ok(JobSaveStep::Store(step)),
        };
        let hold = self.autosave.hold_for_save();
        self.output_job_save_begun(&path);
        let bytes = text.into_bytes();
        let write = JobSaveWrite {
            save,
            job,
            hash: ContentHash::of(&bytes),
            bytes,
            expect,
            hold,
        };
        Ok(JobSaveStep::Store(SaveStep::Write(Box::new(write))))
    }
}

#[cfg(test)]
#[path = "job_save_tests.rs"]
mod tests;
