//! The grant of one delete (write-ledger.md, Stage G; approved by Hakan
//! 2026-12-25). Only admission makes it, here, apart from every command row:
//! it reaches one project's own root, tied to that project's bind, and
//! issues a removal and no other effect.

use signex_commands::admission::{ConfineReach, Decision, RootRole, RuleId, ScopeRefusal, Subject};
use signex_commands::capability::Capability;
use signex_io::{Confine, EffectScope, OriginClass};

use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};
use crate::app::core::project_id::ProjectId;

const DELETE: Action = Action::Row {
    capability: Some(Capability::Delete),
    session_wide: false,
};

impl Admission {
    /// The stamp of one delete by `subject` in `project`.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule: the subject may not delete, or it is not a
    /// person whose reach is the whole store (`PersonOnly`). `RootNotBound`
    /// while `project` has no recorded bind.
    pub(crate) fn admit_delete(
        &self,
        subject: &Subject,
        project: ProjectId,
    ) -> Result<Admitted, NotAdmitted> {
        let (_, actor) = self.allowed(subject, &DELETE, None)?;
        let in_window = self.confine.reach(subject) == ConfineReach::WholeStore;
        if subject.origin() != OriginClass::Person || !in_window {
            return Err(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
        }
        let (root, bind) = self
            .roots
            .project_binding(project)
            .ok_or(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
                RootRole::Project,
            )))?;
        let confine = Confine::new([root.clone()], [root.clone()])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let epoch = self.roots.epoch();
        let scope = EffectScope::new(OriginClass::Person, actor.clone(), confine, epoch)
            .held_by(root.clone(), bind);
        Ok(Admitted::stamp_delete(scope, root.clone()))
    }
}
