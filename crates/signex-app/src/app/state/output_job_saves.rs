//! The save queue of an Export Job, as core operations of [`DocumentState`].
//! One write of a job runs at a time: a save asked meanwhile, or while a run
//! record is added to the file, is written after it. The queue itself is
//! `app/core/output_job_saves.rs`; the app side (`crate::app::output_job`)
//! keeps the calls that wait for an answer.

use std::path::Path;

use signex_commands::admission::Subject;

use super::{DocumentState, WaitedJobSave};
use crate::persist::run_for_a_person;

/// A write of a job that ended, with the save that waited for it.
#[derive(Debug)]
pub(crate) struct EndedJobSave(Option<WaitedJobSave>);

impl EndedJobSave {
    /// The save to write now: only after a write that landed, and only while
    /// the draft is held. A draft let go was written whole.
    pub(crate) fn next(self, is_written: bool, is_held: bool) -> Option<WaitedJobSave> {
        self.0.filter(|_| is_written && is_held)
    }
}

impl DocumentState {
    /// Whether a save of `job` runs or waits.
    pub(crate) fn has_output_job_save(&self, job: &Path) -> bool {
        let writes = self.output_job_saves.writes(job);
        writes.is_some_and(|writes| writes.in_flight || writes.again.is_some())
    }

    /// Whether a run record is being added to the file of `job`.
    pub(crate) fn is_output_job_recording(&self, job: &Path) -> bool {
        let writes = self.output_job_saves.writes(job);
        writes.is_some_and(|writes| writes.records > 0)
    }

    /// Queue a save of `job` behind the write that runs, or the run record
    /// being added to its file: the app's own write, which the save waits for
    /// rather than take it for an outside change. `false`: nothing to wait
    /// for. Nothing more is queued behind a write the store has not answered
    /// by its deadline; the save is then refused and says so.
    pub(crate) fn queue_output_job_save(
        &mut self,
        job: &Path,
        asked_by: &Subject,
        overwrite: bool,
    ) -> bool {
        if self.document_saves.is_store_write_overdue(job) {
            return false;
        }
        let writes = self.output_job_saves.writes_mut(job);
        let Some(writes) = writes.filter(|writes| writes.in_flight || writes.records > 0) else {
            return false;
        };
        match &mut writes.again {
            Some(held) => run_for_a_person(held, asked_by.clone()),
            None => writes.again = Some(asked_by.clone()),
        }
        writes.overwrite |= overwrite;
        true
    }

    /// A write of the draft of `job` runs.
    pub(crate) fn output_job_save_begun(&mut self, job: &Path) {
        self.output_job_saves.entry_of(job).in_flight = true;
    }

    /// The write of the draft of `job` ended.
    #[must_use]
    pub(crate) fn output_job_save_ended(&mut self, job: &Path) -> EndedJobSave {
        let waited = self.output_job_saves.writes_mut(job).and_then(|writes| {
            writes.in_flight = false;
            writes.take_waited()
        });
        self.output_job_saves.drop_idle(job);
        EndedJobSave(waited)
    }

    /// A run ended for `asked_by` while `job` is written: its record, already
    /// in the draft, goes with the write after it. `false`: no write runs.
    pub(crate) fn write_record_with_next_save(&mut self, job: &Path, asked_by: &Subject) -> bool {
        let writes = self.output_job_saves.writes_mut(job);
        let Some(writes) = writes.filter(|writes| writes.in_flight) else {
            return false;
        };
        writes.again.get_or_insert_with(|| asked_by.clone());
        true
    }

    /// A run record's write to the file of `job` starts.
    pub(crate) fn output_job_record_begun(&mut self, job: &Path) {
        self.output_job_saves.entry_of(job).records += 1;
    }

    /// A run record's write to the file of `job` ended.
    pub(crate) fn output_job_record_ended(&mut self, job: &Path) {
        if let Some(writes) = self.output_job_saves.writes_mut(job) {
            writes.records = writes.records.saturating_sub(1);
        }
        self.output_job_saves.drop_idle(job);
    }

    /// The save that waited for the run records of `job`, once the last one
    /// ended and no write of the draft runs.
    pub(crate) fn take_save_after_records(&mut self, job: &Path) -> Option<WaitedJobSave> {
        let writes = self.output_job_saves.writes_mut(job)?;
        if writes.in_flight || writes.records > 0 {
            return None;
        }
        let waited = writes.take_waited();
        self.output_job_saves.drop_idle(job);
        waited
    }
}

#[cfg(test)]
#[path = "output_job_saves_tests.rs"]
mod tests;
