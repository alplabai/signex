//! Store-root binds as the core records them (write-ledger.md, B7): the
//! admission calls the GUI adapter's root binding (`app/root_binding.rs`)
//! makes when a bind or a release completes. Admission keeps the bindings
//! (`core/ports/admission/bound_roots.rs`); these are the only writes to it
//! from outside the core.

use signex_commands::admission::Subject;
use signex_io::{BindEpoch, StoreKey};

use super::{DocumentState, ProjectId};
use crate::app::core::ports::admission::{BindCompletion, BindRecorded, OwedRelease};

impl DocumentState {
    /// Stamp, as `subject`, every root release still owed that it may stamp.
    pub(crate) fn retry_owed_releases(&mut self, subject: &Subject) -> Vec<OwedRelease> {
        self.admission.retry_owed_releases(subject)
    }

    /// Record the bind `completion` of `project`, whose folder's key is now
    /// `current` (`None`: the project closed).
    pub(crate) fn record_project_bind(
        &mut self,
        subject: &Subject,
        project: ProjectId,
        completion: &BindCompletion,
        current: Option<&StoreKey>,
    ) -> BindRecorded {
        (self.admission).record_project_bind(subject, project, completion, current)
    }

    /// Record a run's binds of its folder and its allowed roots; the first
    /// completion that is not a run's bound root refuses them all.
    pub(crate) fn record_run_binds<'a>(
        &mut self,
        run: &'a BindCompletion,
        allow: &'a [BindCompletion],
    ) -> Result<(), &'a BindCompletion> {
        self.admission.record_run_binds(run, allow)
    }

    /// `project` closed: the release of its bind, stamped as `subject`, or
    /// `None` when no bind of it was recorded.
    pub(crate) fn close_project_root(
        &mut self,
        subject: &Subject,
        project: ProjectId,
    ) -> Option<OwedRelease> {
        self.admission.close_project_root(subject, project)
    }

    /// The store answered the release of the bind of `root` at `epoch`.
    pub(crate) fn root_release_completed(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.admission.release_completed(root, epoch);
    }

    /// The release of the bind of `root` at `epoch` did not complete: it
    /// stays owed.
    pub(crate) fn root_release_failed(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.admission.release_failed(root, epoch);
    }
}
