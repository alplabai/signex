//! The folders of documents in no open project, bound while such a document
//! stays open or one Save As runs (write-ledger.md, B7 and shared piece S3).
//! One bind per folder however many documents lie in it; only a person's
//! bind is stamped (`root_grants.rs`), and nothing here binds for a caller.
//! A refused folder keeps its reason until nothing needs it or a person saves
//! there again, so the bind is not asked again at every update.

use signex_commands::admission::Subject;
use signex_io::{BindRefusal, StoreKey};

use super::Admission;
use super::bind_completion::{BindCompletion, BindHolder};
use super::bound_roots::LooseBind;
use super::root_grants::OwedRelease;

impl Admission {
    /// Whether every person is narrowed to a project or a run's roots, as in
    /// a headless run: its start bound all it may reach.
    pub(crate) fn confines_a_person(&self) -> bool {
        self.confine.confines_every_subject_to_project()
    }

    /// The loose folders bound, being bound or refused.
    pub(crate) fn loose_folders(&self) -> impl Iterator<Item = &StoreKey> {
        self.roots.loose_folders()
    }

    /// Whether the bind of the loose `folder` has not answered yet.
    pub(crate) fn is_loose_bind_running(&self, folder: &StoreKey) -> bool {
        matches!(self.roots.loose(folder), Some(LooseBind::Running))
    }

    /// Why the store refused the loose `folder`, if it said why.
    pub(crate) fn loose_refusal(&self, folder: &StoreKey) -> Option<&BindRefusal> {
        match self.roots.loose(folder)? {
            LooseBind::Refused(refusal) => refusal.as_ref(),
            LooseBind::Running | LooseBind::Bound(_) => None,
        }
    }

    /// Whether the bind of the loose `folder` was refused, or gave no answer.
    pub(crate) fn is_loose_refused(&self, folder: &StoreKey) -> bool {
        matches!(self.roots.loose(folder), Some(LooseBind::Refused(_)))
    }

    /// A person asks again for the refused loose `folder`: it is wanted as
    /// if never bound, and the next sync asks for its bind.
    pub(crate) fn forget_loose_refusal(&mut self, folder: &StoreKey) {
        if self.is_loose_refused(folder) {
            // A refused folder holds no bind, so no release is owed.
            let owed = self.roots.begin_closing_loose(folder);
            debug_assert!(owed.is_none(), "a refused folder was bound");
        }
    }

    /// The bind of the loose `folder` was handed to its worker.
    pub(crate) fn loose_bind_started(&mut self, folder: StoreKey) {
        self.roots.set_loose(folder, LooseBind::Running);
    }

    /// The bind of the loose `folder` came back without an answer, or could
    /// not be issued.
    pub(crate) fn loose_bind_failed(&mut self, folder: StoreKey) {
        self.roots.set_loose(folder, LooseBind::Refused(None));
    }

    /// Record the answer to a loose folder's bind. A bind nothing waits for
    /// any more is released, as is one another holder's completion made.
    pub(crate) fn record_loose_bind(
        &mut self,
        subject: &Subject,
        completion: &BindCompletion,
    ) -> Option<OwedRelease> {
        let folder = completion.root().clone();
        let is_awaited =
            completion.holder() == BindHolder::Loose && self.is_loose_bind_running(&folder);
        let Some(epoch) = completion.epoch() else {
            if is_awaited {
                let refusal = completion.refusal().cloned();
                self.roots.set_loose(folder, LooseBind::Refused(refusal));
            }
            return None;
        };
        if is_awaited {
            self.roots.loose_bound(folder, epoch);
            return None;
        }
        self.roots.owe_release(folder.clone(), epoch);
        Some(self.stamp_owed_release(subject, folder, epoch))
    }

    /// Nothing needs the loose `folder` any more: it leaves every confine,
    /// and its bind, if it was bound, is released.
    pub(crate) fn close_loose_folder(
        &mut self,
        subject: &Subject,
        folder: &StoreKey,
    ) -> Option<OwedRelease> {
        let epoch = self.roots.begin_closing_loose(folder)?;
        Some(self.stamp_owed_release(subject, folder.clone(), epoch))
    }
}
