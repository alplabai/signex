//! The grant of one git write a person starts (ADR-0006, port table:
//! `VersionRecorder`; 2026-12-26): a repository's setup, its
//! author, a new branch or tag, or a branch switch. Only admission makes it,
//! here, apart from every command row, and only for the person in the
//! window: the repository may start above the project's folder, and a switch
//! rewrites the files of everything in it. It reaches that one repository
//! and issues no other effect.

use signex_commands::admission::{ScopeRefusal, Subject};
use signex_commands::capability::Capability;
use signex_io::{Confine, EffectScope, OriginClass, StoreKey};

use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};

pub(super) const SAVE: Action = Action::Row {
    capability: Some(Capability::Save),
    session_wide: false,
};

impl Admission {
    /// The stamp of a write by `subject` to the repository at `folder`,
    /// whether a bind holds the folder or not.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule: the subject may not save, or it is not the
    /// person in the window (`PersonOnly`). Neither says whether a folder
    /// is bound.
    pub(crate) fn admit_repository_write(
        &self,
        subject: &Subject,
        folder: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        let (_, actor) = self.allowed(subject, &SAVE, None)?;
        self.only_the_person_in_the_window(subject)?;
        let confine = Confine::new([folder.clone()], [folder.clone()])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let epoch = self.roots.epoch();
        let scope = EffectScope::new(OriginClass::Person, actor.clone(), confine, epoch);
        Ok(Admitted::stamp_repository_write(scope, folder))
    }
}
