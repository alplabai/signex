//! The grants of the recovery copies (ADR-0006, port table: `RecoveryStore`,
//! 5a). Only admission makes them, here, apart from every command row, for
//! whoever may save. A stamp names the documents one job is about, whether a
//! bind holds them or not, and issues recovery effects and no other: the
//! documents themselves are only ever compared with their copies, never
//! written.

use std::collections::BTreeSet;

use signex_commands::admission::Subject;
#[cfg(any(test, feature = "__internal_tests"))]
use signex_io::{ActorId, BindEpoch, EffectScope, OriginClass};
use signex_io::{Confine, CopyReach, StoreKey};

use super::history_view::confine_to;
use super::repository_write::SAVE;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted};

impl Admission {
    /// The stamp of a check or a read of the copy of `document`. Its scope
    /// writes no document. It tidies the copy ([`CopyReach::TidiesRead`]): one
    /// that holds nothing new goes, also beside a read-only document, and one
    /// it finds different stays.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule: the subject may not save.
    pub(crate) fn admit_recovery_check(
        &self,
        subject: &Subject,
        document: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        let scope = self.record_scope(subject, &SAVE, confine_to(&document))?;
        let scope = scope.reaching_copies(CopyReach::TidiesRead);
        let documents = BTreeSet::from([document]);
        Ok(Admitted::stamp_recovery_copy(scope, documents))
    }

    /// The stamp of the start's pass over the whole store, kept in `folder`:
    /// the owed moves of every document and the temp files a stopped write
    /// left.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_recovery_check`], and `Decided` (`PersonOnly`) for
    /// every subject but the person in the window.
    pub(crate) fn admit_recovery_store(
        &self,
        subject: &Subject,
        folder: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        let scope = self.record_scope(subject, &SAVE, confine_to(&folder))?;
        self.only_the_person_in_the_window(subject)?;
        let scope = scope.reaching_copies(CopyReach::WholeStore);
        Ok(Admitted::stamp_recovery_copy(
            scope,
            BTreeSet::from([folder]),
        ))
    }

    /// The stamp of one job that keeps, moves or drops the copies of
    /// `documents`, each one document or all of those below a folder
    /// (`signex_io::documents_below`). The scope names them to write, since
    /// the store changes a copy only under a scope that does.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_recovery_check`], and `Scope` for no document at all.
    pub(crate) fn admit_recovery_copies(
        &self,
        subject: &Subject,
        documents: BTreeSet<StoreKey>,
    ) -> Result<Admitted, NotAdmitted> {
        let confine = Confine::new(documents.clone(), documents.clone());
        self.record_scope(subject, &SAVE, confine)
            .map(|scope| Admitted::stamp_recovery_copy(scope, documents))
    }
}

/// The stamp of a test's job over its own folder, which no app admits. Its
/// scope reaches the copies `reach` says.
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) fn recovery_stamp_for_tests(
    documents: BTreeSet<StoreKey>,
    reach: CopyReach,
) -> Admitted {
    let confine = Confine::new(documents.clone(), documents.clone()).expect("a document");
    // ast-grep-ignore: no-raw-literal-widget (an actor id, not a widget)
    let actor = ActorId::opaque("recovery-tests").expect("an actor id");
    let scope = EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::new(1));
    Admitted::stamp_recovery_copy(scope.reaching_copies(reach), documents)
}
