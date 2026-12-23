//! The journal read grant (IO grant series S5a): the one stamp a journal is
//! read under. Only admission makes it, here, apart from every command row.
//! It is what makes the read read-only: `Effect::issue` lets it issue a
//! read of its one project's one journal and no other effect, whatever the
//! scope reaches. It reaches the project's own root alone, tied to that
//! project's bind (ADR-0008 D4). It runs no decision and journals nothing.

use signex_commands::admission::{Decision, RootRole, ScopeRefusal, Subject};
use signex_io::{Confine, EffectScope, JOURNAL_FOLDER, JournalKind, JournalRead};

use super::stamp::NotAdmitted;
use super::{Admission, Admitted};
use crate::app::core::project_id::ProjectId;

impl Admission {
    /// The stamp of one read of `kind`'s journal of `project` for
    /// `subject`. Unlike the append stamp, which records what happened to
    /// any subject, a read hands a project's history to the subject, so
    /// the subject must hold a ceiling with project read: a non-member, a
    /// member without it and the core's own service get no stamp, whether
    /// the project is bound or not.
    ///
    /// The scope reads the project root; its write set is the journal's
    /// own key, which no bind holds, since a confine needs one. That is a
    /// second layer only: the stamp issues no write either way.
    ///
    /// # Errors
    ///
    /// `Decided` with the subject step's rule; `RootNotBound` while
    /// `project` has no recorded bind.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the commit summary reads through it from S5a commit 5"
        )
    )]
    pub(crate) fn admit_journal_read(
        &self,
        subject: &Subject,
        project: ProjectId,
        kind: JournalKind,
    ) -> Result<Admitted, NotAdmitted> {
        self.subject_step(subject)
            .map_err(|rule| NotAdmitted::Decided(Decision::deny(rule)))?;
        let actor = subject
            .actor()
            .ok_or(NotAdmitted::Scope(ScopeRefusal::ServiceRowsNotBound))?;
        let (root, bind) = self
            .roots
            .project_binding(project)
            .ok_or(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
                RootRole::Project,
            )))?;
        let journal = root
            .join(JOURNAL_FOLDER)
            .and_then(|folder| folder.join(kind.file_name()))
            .map_err(|_| NotAdmitted::Scope(ScopeRefusal::RootNotBound(RootRole::Project)))?;
        let confine = Confine::new([root.clone()], [journal])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let scope = EffectScope::new(subject.origin(), actor.clone(), confine, self.roots.epoch())
            .held_by(root.clone(), bind);
        let read = JournalRead {
            project: root.clone(),
            kind,
        };
        Ok(Admitted::stamp_journal_read(scope, read))
    }
}
