//! The one-shot grant of a file the person picked in a save dialog
//! (maintainer decision A of 2026-12-19; write-ledger.md, "A picked file").
//! Only admission makes it, here, apart from every command row: it reaches
//! that one file, gives no right on its folder and records no bind.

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
        let confine = Confine::new([file.clone()], [file.clone()])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let scope = EffectScope::new(
            OriginClass::Person,
            actor.clone(),
            confine,
            self.roots.epoch(),
        );
        Ok(Admitted::stamp_picked_file(scope, file))
    }
}
