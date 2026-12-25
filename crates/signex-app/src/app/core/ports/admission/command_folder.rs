//! The one-shot grant of a command's export into a folder outside every open
//! project (write-ledger.md, "A command's export"). Such a folder has no
//! bound root, so the stamp issues the folder write by path and nothing
//! else. It is never a picked folder's grant.

use signex_commands::admission::{ScopeRefusal, Subject};
use signex_io::{Confine, EffectScope, StoreKey};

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
        let (capability, actor) = self.allowed(subject, action, None)?;
        let reach = within.unwrap_or_else(|| folder.clone());
        let confine = Confine::new([reach.clone()], [reach])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let epoch = self.roots.epoch();
        let scope = EffectScope::new(subject.origin(), actor.clone(), confine, epoch);
        Ok(Admitted::stamp_command_folder(scope, capability, folder))
    }
}
