//! Store-root binds as the core records them (write-ledger.md, B7): the
//! admission calls the GUI adapter's root binding (`app/root_binding.rs`)
//! makes when a bind or a release completes. Admission keeps the bindings
//! (`core/ports/admission/bound_roots.rs`); these are the only writes to it
//! from outside the core. A person's command is admitted over those
//! bindings here too.

use signex_commands::admission::{ScopeTarget, Subject};
use signex_io::{BindEpoch, OriginClass, StoreKey};

use super::{DocumentState, ProjectId};
use crate::app::core::ports::admission::{
    Action, Admitted, BindCompletion, BindRecorded, EffectTarget, NotAdmitted, OwedRelease,
};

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

    /// Admit a person's command of `action` on `project` over the roots
    /// bound now, its effects reaching `target` and touching only `on`. No
    /// agent mode takes part.
    pub(crate) fn admit_person_command(
        &self,
        subject: &Subject,
        action: &Action,
        project: Option<ProjectId>,
        target: ScopeTarget,
        on: EffectTarget,
    ) -> Result<Admitted, NotAdmitted> {
        debug_assert_eq!(subject.origin(), OriginClass::Person, "a person's command");
        self.admission
            .admit(subject, action, None, project, target, on)
    }

    /// Admit `asked_by`'s `action`, an open or a save of a document of
    /// `project`, over the roots bound now.
    pub(crate) fn admit_document_command(
        &self,
        asked_by: &Subject,
        action: &Action,
        project: Option<ProjectId>,
        target: ScopeTarget,
        on: EffectTarget,
    ) -> Result<Admitted, NotAdmitted> {
        self.admission
            .admit(asked_by, action, None, project, target, on)
    }

    /// Admit one delete by `asked_by` in `project`.
    pub(crate) fn admit_delete(
        &self,
        asked_by: &Subject,
        project: ProjectId,
    ) -> Result<Admitted, NotAdmitted> {
        self.admission.admit_delete(asked_by, project)
    }

    /// The store answered the release of the bind of `root` at `epoch`.
    pub(crate) fn root_release_completed(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.admission.release_completed(root, epoch);
    }

    /// The bind of the loose `folder` was handed to its worker.
    pub(crate) fn loose_bind_started(&mut self, folder: StoreKey) {
        self.admission.loose_bind_started(folder);
    }

    /// A person saves into the refused loose `folder` again.
    pub(crate) fn forget_loose_refusal(&mut self, folder: &StoreKey) {
        self.admission.forget_loose_refusal(folder);
    }

    /// The bind of the loose `folder` gave no answer, or was not issued.
    pub(crate) fn loose_bind_failed(&mut self, folder: StoreKey) {
        self.admission.loose_bind_failed(folder);
    }

    /// Record the answer to a loose folder's bind; the release of one
    /// nothing waits for any more.
    pub(crate) fn record_loose_bind(
        &mut self,
        subject: &Subject,
        completion: &BindCompletion,
    ) -> Option<OwedRelease> {
        self.admission.record_loose_bind(subject, completion)
    }

    /// Nothing needs the loose `folder` any more: the release of its bind.
    pub(crate) fn close_loose_folder(
        &mut self,
        subject: &Subject,
        folder: &StoreKey,
    ) -> Option<OwedRelease> {
        self.admission.close_loose_folder(subject, folder)
    }

    /// The release of the bind of `root` at `epoch` did not complete: it
    /// stays owed.
    pub(crate) fn root_release_failed(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.admission.release_failed(root, epoch);
    }
}
