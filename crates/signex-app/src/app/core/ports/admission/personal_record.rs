//! The grant of a person's own record of one project's notebook results
//! (ADR-0006, port table: `PersonalStore`, N11; #4205). Only admission makes
//! it, here, apart from every command row, for whoever may read or save in
//! the project. It names that one kind and that one project, whether a bind
//! holds the project's folder or not: nothing in the folder is reached by
//! it. It issues the record's read, or its read and its write, and no other
//! effect.

use signex_commands::admission::{ScopeRefusal, Subject};
use signex_io::{Confine, ConfineError, EffectScope, PersonalItem, PersonalKind, StoreKey};

use super::history_view::{READ, confine_to};
use super::repository_write::SAVE;
use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};

impl Admission {
    /// The stamp of a read by `subject` of the record of `project`'s
    /// results. Its scope reaches nothing to write.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule: the subject may not read. It does not say
    /// whether a folder is bound.
    pub(crate) fn admit_result_record_read(
        &self,
        subject: &Subject,
        project: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        self.record_scope(subject, &READ, confine_to(&project))
            .map(|scope| Admitted::stamp_personal_read(scope, results_of(project)))
    }

    /// The stamp of a save by `subject` of the record of `project`'s
    /// results, and of the reads that save needs.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_result_record_read`], for a subject that may not
    /// save.
    pub(crate) fn admit_result_record_save(
        &self,
        subject: &Subject,
        project: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        let confine = Confine::new([project.clone()], [project.clone()]);
        self.record_scope(subject, &SAVE, confine)
            .map(|scope| Admitted::stamp_personal_save(scope, results_of(project)))
    }

    /// The scope over `confine` of `action` for `subject`, with no bind asked
    /// for. The library slice's grants use it too.
    pub(super) fn record_scope(
        &self,
        subject: &Subject,
        action: &Action,
        confine: Result<Confine, ConfineError>,
    ) -> Result<EffectScope, NotAdmitted> {
        let (_, actor) = self.allowed(subject, action, None)?;
        let confine = confine.map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let epoch = self.roots.epoch();
        Ok(EffectScope::new(
            subject.origin(),
            actor.clone(),
            confine,
            epoch,
        ))
    }
}

fn results_of(project: StoreKey) -> PersonalItem {
    PersonalItem {
        kind: PersonalKind::NOTEBOOK_RESULTS,
        item: project,
    }
}
