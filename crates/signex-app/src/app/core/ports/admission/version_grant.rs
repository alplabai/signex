//! The grant of one commit in a project's history (ADR-0006, port table:
//! `VersionRecorder`). Only admission makes it, here, apart from every
//! command row: a commit follows a write that ended, so it is admitted again
//! for the subject that asked for the write (ADR-0008 D9). It reaches one
//! project's own root, tied to that project's bind.

use signex_commands::admission::{RootRole, ScopeRefusal, Subject};
use signex_commands::capability::Capability;
use signex_io::{Confine, EffectScope};

use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};
use crate::app::core::project_id::ProjectId;

const SAVE: Action = Action::Row {
    capability: Some(Capability::Save),
    session_wide: false,
};

impl Admission {
    /// The stamp of one commit in `project` for `subject`, who asked for the
    /// write it records. No agent mode takes part, as in the save's own
    /// admission.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule when the subject may not save (any more);
    /// `RootNotBound` while `project` has no recorded bind.
    pub(crate) fn admit_version_record(
        &self,
        subject: &Subject,
        project: ProjectId,
    ) -> Result<Admitted, NotAdmitted> {
        let (_, actor) = self.allowed(subject, &SAVE, None)?;
        let (root, bind) = self
            .roots
            .project_binding(project)
            .ok_or(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
                RootRole::Project,
            )))?;
        let confine = Confine::new([root.clone()], [root.clone()])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let scope = EffectScope::new(subject.origin(), actor.clone(), confine, self.roots.epoch())
            .held_by(root.clone(), bind);
        Ok(Admitted::stamp_version_record(scope, root.clone()))
    }
}
