//! The one-shot grants of a file or a folder the person picked in a dialog
//! (maintainer decisions of 2026-12-19 and 2026-12-23; write-ledger.md, "A
//! picked file", "A picked folder"). Only admission makes them, here, apart
//! from every command row: a file's reaches that one file and gives no right
//! on its folder, a folder's reaches the files of one export under it, and
//! neither records a bind.

use signex_commands::admission::{ConfineReach, Decision, RuleId, ScopeRefusal, Subject};
use signex_commands::capability::Capability;
use signex_commands::permission::PermissionVerdict;
use signex_io::{Confine, EffectScope, OriginClass, StoreKey};

use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};

/// Every picked export is admitted as an export, whatever dialog asked.
const EXPORT: Action = Action::Row {
    capability: Some(Capability::Export),
    session_wide: false,
};

impl Admission {
    /// The stamp of the write of `file`, which `subject` picked.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule: the subject may not export, or it is not a
    /// person whose reach is the whole store (`PersonOnly`). An agent never
    /// is, and a headless run's confine rule keeps every subject inside the
    /// project.
    pub(crate) fn admit_picked_file(
        &self,
        subject: &Subject,
        file: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        self.picked_scope(subject, &file)
            .map(|scope| Admitted::stamp_picked_file(scope, file))
    }

    /// The stamp of one export's files under `folder`, which `subject`
    /// picked.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_picked_file`].
    pub(crate) fn admit_picked_folder(
        &self,
        subject: &Subject,
        folder: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        self.picked_scope(subject, &folder)
            .map(|scope| Admitted::stamp_picked_folder(scope, folder))
    }

    /// The scope of an export to the `picked` place alone.
    fn picked_scope(
        &self,
        subject: &Subject,
        picked: &StoreKey,
    ) -> Result<EffectScope, NotAdmitted> {
        let decision = self.decide(subject, &EXPORT, None);
        if decision.verdict != PermissionVerdict::Allow {
            return Err(NotAdmitted::Decided(decision));
        }
        let in_window = self.confine.reach(subject) == ConfineReach::WholeStore;
        let (OriginClass::Person, Some(actor), true) =
            (subject.origin(), subject.actor(), in_window)
        else {
            return Err(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
        };
        let confine = Confine::new([picked.clone()], [picked.clone()])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        Ok(EffectScope::new(
            OriginClass::Person,
            actor.clone(),
            confine,
            self.roots.epoch(),
        ))
    }
}
