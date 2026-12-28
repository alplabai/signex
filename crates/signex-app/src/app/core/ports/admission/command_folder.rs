//! The one-shot grant of a command's export into a folder outside every open
//! project (write-ledger.md, "A command's export"). Such a folder has no
//! bound root, so the stamp issues the folder write by path and nothing
//! else. It is never a picked folder's grant. Listing that folder has a stamp
//! of its own, which writes nothing.

use signex_commands::admission::{ScopeRefusal, Subject};
use signex_commands::capability::Capability;
use signex_io::{Confine, ConfineError, EffectScope, StoreKey};

use super::history_view::confine_to;
use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};

impl Admission {
    /// The stamp of the files a command of `action` makes under `folder` for
    /// `subject`. `within` is the folder an agent's writes are kept in: the
    /// scope then confines the write to it, which the store checks on the
    /// disk. Without it the scope names `folder` alone.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule when `subject` may not run the command,
    /// `Scope` for a row that stamps no scope.
    pub(crate) fn admit_command_folder(
        &self,
        subject: &Subject,
        action: &Action,
        folder: StoreKey,
        within: Option<StoreKey>,
    ) -> Result<Admitted, NotAdmitted> {
        let reach = within.unwrap_or_else(|| folder.clone());
        let confine = Confine::new([reach.clone()], [reach]);
        let (scope, capability) = self.command_folder_scope(subject, action, confine)?;
        Ok(Admitted::stamp_command_folder(scope, capability, folder))
    }

    /// The stamp of the listing of the one `folder` a command of `action`
    /// exports into for `subject`, asked on that command's own row. `within`
    /// confines the read as it does the write; nothing can be written.
    ///
    /// # Errors
    ///
    /// As [`Self::admit_command_folder`], for the same subjects.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the fabrication outputs ask for it when slice 5d moves them"
        )
    )]
    pub(crate) fn admit_command_folder_listing(
        &self,
        subject: &Subject,
        action: &Action,
        folder: StoreKey,
        within: Option<StoreKey>,
    ) -> Result<Admitted, NotAdmitted> {
        let confine = confine_to(within.as_ref().unwrap_or(&folder));
        let (scope, _) = self.command_folder_scope(subject, action, confine)?;
        Ok(Admitted::stamp_folder_listing(scope, folder))
    }

    /// The scope over `confine` of a command of `action` for `subject`, and
    /// the capability of its row.
    fn command_folder_scope(
        &self,
        subject: &Subject,
        action: &Action,
        confine: Result<Confine, ConfineError>,
    ) -> Result<(EffectScope, Capability), NotAdmitted> {
        let (capability, actor) = self.allowed(subject, action, None)?;
        let confine = confine.map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let epoch = self.roots.epoch();
        let scope = EffectScope::new(subject.origin(), actor.clone(), confine, epoch);
        Ok((scope, capability))
    }
}
