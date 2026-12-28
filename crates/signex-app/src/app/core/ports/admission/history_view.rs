//! The grant of one look at a document's history (ADR-0006, port table:
//! `VersionHistory`; approved by Hakan 2026-12-25). Only admission makes it,
//! here, apart from every command row, and only for the person in the
//! window: the answer may come from a repository above the document's own
//! folder. It issues the history questions about that one document and no
//! other effect.

use signex_commands::admission::{ScopeRefusal, Subject};
use signex_commands::capability::Capability;
use signex_io::{ActorId, Confine, ConfineError, EffectScope, OriginClass, StoreKey};

use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};

pub(super) const READ: Action = Action::Row {
    capability: Some(Capability::Read),
    session_wide: false,
};

/// A confine needs a write key; no bind ever holds this one below the
/// document, so the scope reaches nothing to write.
const WRITES_NOWHERE: &str = ".history-view";

impl Admission {
    /// The stamp of a look at the history of `document` by `subject`.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule: the subject may not read, or it is not the
    /// person in the window (`PersonOnly`). Neither says whether a folder
    /// is bound.
    pub(crate) fn admit_history_view(
        &self,
        subject: &Subject,
        document: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        let actor = self.may_view_history(subject)?;
        let confine = confine_to(&document)
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let epoch = self.roots.epoch();
        let scope = EffectScope::new(OriginClass::Person, actor.clone(), confine, epoch);
        Ok(Admitted::stamp_history_view(scope, document))
    }

    /// The person `subject` is, when a look at a history is theirs to make.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_history_view`].
    pub(crate) fn may_view_history<'s>(
        &self,
        subject: &'s Subject,
    ) -> Result<&'s ActorId, NotAdmitted> {
        let (_, actor) = self.allowed(subject, &READ, None)?;
        self.only_the_person_in_the_window(subject)?;
        Ok(actor)
    }
}

/// The document alone, whether a bind holds its folder or not. This is the
/// one place that decides a look at the history needs no bind. The read of a
/// picked file and the listing of an export's folder are confined the same
/// way (`picked_file.rs`, `command_folder.rs`).
pub(super) fn confine_to(document: &StoreKey) -> Result<Confine, ConfineError> {
    Confine::new([document.clone()], document.join(WRITES_NOWHERE))
}
