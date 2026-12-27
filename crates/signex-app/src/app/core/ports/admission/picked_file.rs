//! The one-shot grants of a file or a folder the person picked in a dialog
//! (maintainer decisions of 2026-12-19 and 2026-12-23; write-ledger.md, "A
//! picked file", "A picked folder"). Only admission makes them, here, apart
//! from every command row: a file's reaches that one file, to write it or to
//! read it, and gives no right on its folder, a folder's reaches the files of
//! one export under it, and none records a bind.

use signex_commands::admission::{ScopeRefusal, Subject};
use signex_commands::capability::Capability;
use signex_io::{Confine, ConfineError, EffectScope, OriginClass, StoreKey};

use super::history_view::{READ, confine_to};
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
        self.export_scope(subject, &file)
            .map(|scope| Admitted::stamp_picked_file(scope, file))
    }

    /// The stamp of the read of `file`, which `subject` picked. Its scope
    /// reaches nothing to write.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_picked_file`], for a subject that may not read.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "slice 5b's open route calls it first")
    )]
    pub(crate) fn admit_picked_read(
        &self,
        subject: &Subject,
        file: StoreKey,
    ) -> Result<Admitted, NotAdmitted> {
        self.picked_scope(subject, &READ, confine_to(&file))
            .map(|scope| Admitted::stamp_picked_read(scope, file))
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
        self.export_scope(subject, &folder)
            .map(|scope| Admitted::stamp_picked_folder(scope, folder))
    }

    /// The scope of an export to the `picked` place alone.
    fn export_scope(
        &self,
        subject: &Subject,
        picked: &StoreKey,
    ) -> Result<EffectScope, NotAdmitted> {
        let confine = Confine::new([picked.clone()], [picked.clone()]);
        self.picked_scope(subject, &EXPORT, confine)
    }

    /// The scope over `confine` of what `action` does at a place `subject`
    /// picked.
    fn picked_scope(
        &self,
        subject: &Subject,
        action: &Action,
        confine: Result<Confine, ConfineError>,
    ) -> Result<EffectScope, NotAdmitted> {
        let (_, actor) = self.allowed(subject, action, None)?;
        self.only_the_person_in_the_window(subject)?;
        let confine = confine.map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        Ok(EffectScope::new(
            OriginClass::Person,
            actor.clone(),
            confine,
            self.roots.epoch(),
        ))
    }
}
