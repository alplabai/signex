//! The project commits as the core keeps them
//! (`core/version_queue.rs`): the only writes to the queue from outside it.

use std::path::Path;

use super::{DocumentState, ProjectId};
use crate::app::core::ports::admission::{Admission, Admitted, NotAdmitted};
use crate::app::core::version_queue::{
    DeferredCommit, Enqueued, OnMerge, QueuedCommit, RepoFile, VersionQueue,
};

impl DocumentState {
    /// Queue `commit`; `sequence` is its write's position in the
    /// document-save ledger, `0` for a write that has none.
    pub(crate) fn queue_version(
        &mut self,
        commit: QueuedCommit,
        sequence: u64,
        on_merge: OnMerge,
    ) -> Enqueued {
        self.version_queue.enqueue(commit, sequence, on_merge)
    }

    /// Keep `commit` until its project's folder has moved.
    pub(crate) fn defer_version(&mut self, commit: DeferredCommit) {
        self.version_queue.defer(commit);
    }

    /// The commits kept while the folder of `project` moved.
    pub(crate) fn take_deferred_versions(&mut self, project: ProjectId) -> Vec<DeferredCommit> {
        self.version_queue.take_deferred(project)
    }

    /// Lend the queue out to start its commits: what decides whether one may
    /// start needs the whole app. [`Self::return_version_queue`] puts it back.
    pub(crate) fn lend_version_queue(&mut self) -> VersionQueue {
        std::mem::take(&mut self.version_queue)
    }

    pub(crate) fn return_version_queue(&mut self, queue: VersionQueue) {
        self.version_queue = queue;
    }

    /// `project` closes and its folder is still bound: admit each of its
    /// queued commits now.
    pub(crate) fn admit_closing_versions(
        &mut self,
        project: ProjectId,
        admit: impl Fn(&Admission, &QueuedCommit) -> Result<Admitted, NotAdmitted>,
    ) {
        let admission = &self.admission;
        self.version_queue
            .admit_closing(project, |commit| admit(admission, commit));
    }

    /// The app goes: drop the queued commits of `project`. Their files.
    pub(crate) fn take_queued_versions(&mut self, project: ProjectId) -> Vec<RepoFile> {
        self.version_queue.take_queued(project)
    }

    /// The commit running in the repository at `root` ended.
    pub(crate) fn version_ended(&mut self, root: &Path) {
        self.version_queue.finish(root);
    }

    /// No repository may be started in `root` (#1205); whether that is news.
    pub(crate) fn pause_versions(&mut self, root: &Path) -> bool {
        self.version_queue.pause(root)
    }

    /// The next refusal in `root` is news again.
    pub(crate) fn forget_version_pause(&mut self, root: &Path) {
        self.version_queue.forget_pause(root);
    }
}
