//! The writes of each Export Job that run, and the saves that wait for them:
//! plain state, UI-free (ADR-0006). The operations over it are
//! `DocumentState`'s (`app/state/output_job_saves.rs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;

/// The writes of each job that runs one or waits for one.
#[derive(Debug, Default)]
pub(crate) struct OutputJobSaves(HashMap<PathBuf, JobWrites>);

#[derive(Debug, Default)]
pub(crate) struct JobWrites {
    pub(crate) in_flight: bool,
    /// The draft is written again after it, for the subject that asked first,
    /// or for the person once a person asked too.
    pub(crate) again: Option<Subject>,
    /// The write after it overwrites an outside change: the person chose
    /// Overwrite on the File Changed on Disk card.
    pub(crate) overwrite: bool,
    /// Run records being added to the file.
    pub(crate) records: usize,
}

/// A save of a job that waited and may be written now.
#[derive(Debug, PartialEq)]
pub(crate) struct WaitedJobSave {
    pub(crate) asked_by: Subject,
    /// Replace the outside change the person was shown.
    pub(crate) overwrite: bool,
}

impl JobWrites {
    pub(crate) fn take_waited(&mut self) -> Option<WaitedJobSave> {
        let overwrite = std::mem::take(&mut self.overwrite);
        (self.again.take()).map(|asked_by| WaitedJobSave {
            asked_by,
            overwrite,
        })
    }
}

impl OutputJobSaves {
    pub(crate) fn writes(&self, job: &Path) -> Option<&JobWrites> {
        self.0.get(job)
    }

    pub(crate) fn writes_mut(&mut self, job: &Path) -> Option<&mut JobWrites> {
        self.0.get_mut(job)
    }

    pub(crate) fn entry_of(&mut self, job: &Path) -> &mut JobWrites {
        self.0.entry(job.to_path_buf()).or_default()
    }

    pub(crate) fn drop_idle(&mut self, job: &Path) {
        let is_idle =
            |writes: &JobWrites| !writes.in_flight && writes.again.is_none() && writes.records == 0;
        if self.0.get(job).is_some_and(is_idle) {
            self.0.remove(job);
        }
    }

    /// Who the save that waits for `job` is for.
    #[cfg(test)]
    pub(crate) fn waits_for(&self, job: &Path) -> Option<&Subject> {
        self.0.get(job)?.again.as_ref()
    }
}
