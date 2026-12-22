//! The journal append grant (IO grant series S4, round 13): the one stamp a
//! journal line is written under. Only admission makes it, here, apart
//! from every command row: it reaches the project's own root alone, tied
//! to that project's bind (ADR-0008 D4), and issues only an append to one
//! of the project's three journals. It runs no decision and journals
//! nothing, so writing an admission line never journals itself.

use signex_commands::admission::{RootRole, ScopeRefusal, Subject};
use signex_io::{Confine, EffectScope};

use super::stamp::NotAdmitted;
use super::{Admission, Admitted};
use crate::app::core::project_id::ProjectId;

impl Admission {
    /// The stamp of one journal line about `subject` in `project`. The line
    /// records what happened to the subject, a refusal included, so the
    /// stamp asks no ceiling of it: a subject admission refused (no
    /// membership, not a member) still has its refusal journaled. It is
    /// the line's authority, never the subject's: it reaches nothing but
    /// the append.
    ///
    /// # Errors
    ///
    /// `ServiceRowsNotBound` for the core's own service, which acts for no
    /// member and is not widened to journal, and `RootNotBound` while
    /// `project` has no recorded bind: its bind is still running, was
    /// refused, or the project closed.
    pub(crate) fn admit_journal(
        &self,
        subject: &Subject,
        project: ProjectId,
    ) -> Result<Admitted, NotAdmitted> {
        let actor = subject
            .actor()
            .ok_or(NotAdmitted::Scope(ScopeRefusal::ServiceRowsNotBound))?;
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
        Ok(Admitted::stamp_journal_append(scope, root.clone()))
    }
}
