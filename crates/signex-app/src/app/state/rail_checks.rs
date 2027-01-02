//! The running rail rename (#4445), and the finished ones whose nets are still
//! to be compared (#4071): queued by the write, taken by the update loop.

use super::{DocumentState, ProjectId};
use crate::app::core::rail_rename::{RailCheck, RailRename, RunningRename};

impl DocumentState {
    /// Make `rename` in `project` the running one: the job it runs as.
    pub(crate) fn run_rail_rename(&mut self, rename: RailRename, project: ProjectId) -> u64 {
        let epoch = self.documents_epoch;
        let state = &mut self.rail_rename;
        state.next_job += 1;
        let job = state.next_job;
        state.running = Some(RunningRename {
            job,
            rename,
            epoch,
            project,
            read: None,
        });
        job
    }

    /// The running rename reads `project` as it is now.
    pub(crate) fn rail_rename_reads(&mut self, project: ProjectId) {
        let epoch = self.documents_epoch;
        if let Some(running) = self.rail_rename.running.as_mut() {
            running.epoch = epoch;
            running.project = project;
        }
    }

    /// Keep `check` until the update loop starts it.
    pub(crate) fn queue_rail_check(&mut self, check: RailCheck) {
        self.rail_rename.checks.push(check);
    }

    /// The checks queued since the last call.
    pub(crate) fn take_rail_checks(&mut self) -> Vec<RailCheck> {
        std::mem::take(&mut self.rail_rename.checks)
    }
}
