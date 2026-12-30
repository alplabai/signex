//! The grants of the library slice (ADR-0006, port table, S-L): a library
//! outside every open project, the distributors, the person's credentials and
//! a converter run. Only admission makes them, here, apart from every command
//! row, and each issues its own port's effects and no other. A library inside
//! an open project is a command's, under [`Admission::admit`].

use signex_commands::admission::{Decision, RuleId, Subject};
use signex_io::{Confine, EffectScope, OriginClass, StoreKey};

use super::history_view::{READ, confine_to};
use super::repository_write::SAVE;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted};

/// The key an account grant is confined to: such a grant reaches no store.
const NO_STORE: &str = "/.signex-no-store";

impl Admission {
    /// The stamp of `subject`'s reads of `library`. The caller answers for
    /// the library being one the person opened.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule when `subject` may not read.
    pub(crate) fn admit_library_read(
        &self,
        subject: &Subject,
        library: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        self.record_scope(subject, &READ, confine_to(&library))
            .map(|scope| Admitted::stamp_library_read(scope, library))
    }

    /// The stamp of `subject`'s writes to `library`, its row locks and a
    /// price refresh included, and of the reads they need. The caller answers
    /// for the library being outside every open project: one inside is saved
    /// under its command's stamp. No rename goes under this one: only a
    /// project's own library is renamed, and the rename's stamp reaches the
    /// project's folder, so both names of the file.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule when `subject` may not save.
    pub(crate) fn admit_library_save(
        &self,
        subject: &Subject,
        library: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        let confine = Confine::new([library.clone()], [library.clone()]);
        self.record_scope(subject, &SAVE, confine)
            .map(|scope| Admitted::stamp_library_save(scope, library))
    }

    /// The stamp of the edit locks of `library`'s rows that an editor of
    /// `subject` takes, keeps and gives up, and of nothing else. Opening a
    /// row takes its lock, so this is decided as the read it goes with; the
    /// row itself is written under [`Self::admit_library_save`].
    ///
    /// # Errors
    ///
    /// `Decided` with the rule when `subject` may not read.
    pub(crate) fn admit_row_lock(
        &self,
        subject: &Subject,
        library: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        let confine = Confine::new([library.clone()], [library.clone()]);
        self.record_scope(subject, &READ, confine)
            .map(|scope| Admitted::stamp_row_lock(scope, library))
    }

    /// The stamp of a key test or a sign-in with a distributor.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_credentials`].
    pub(crate) fn admit_distributor(&self, subject: &Subject) -> Result<Admitted, NotAdmitted> {
        self.account_scope(subject).map(Admitted::stamp_distributor)
    }

    /// The stamp of a change to the person's stored credentials, for the
    /// person alone: in the window, or on a command line.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule: the subject may not save, or it is no person
    /// (`PersonOnly`).
    pub(crate) fn admit_credentials(&self, subject: &Subject) -> Result<Admitted, NotAdmitted> {
        self.account_scope(subject).map(Admitted::stamp_credentials)
    }

    /// The stamp of one converter run that writes under `output`, for the
    /// person alone: it starts a program.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_credentials`].
    pub(crate) fn admit_converter(
        &self,
        subject: &Subject,
        output: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        only_a_person(subject)?;
        let confine = Confine::new([output.clone()], [output.clone()]);
        self.record_scope(subject, &SAVE, confine)
            .map(|scope| Admitted::stamp_converter(scope, output))
    }

    fn account_scope(&self, subject: &Subject) -> Result<EffectScope, NotAdmitted> {
        only_a_person(subject)?;
        let confine = Confine::new(StoreKey::root(NO_STORE), StoreKey::root(NO_STORE));
        self.record_scope(subject, &SAVE, confine)
    }
}

/// Refuse every subject but a person, a headless run's included.
fn only_a_person(subject: &Subject) -> Result<(), NotAdmitted> {
    if subject.origin() == OriginClass::Person {
        Ok(())
    } else {
        Err(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)))
    }
}
