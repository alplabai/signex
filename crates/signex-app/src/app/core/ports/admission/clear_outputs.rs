//! The grant of one run's Clear (docs/OUTPUT_JOBS.md, "Package"; approved by
//! Hakan 2026-12-28): the files of earlier runs a package found in its
//! folder, and nothing else. It is asked with the run, on the run's own row
//! and for whoever asked for the run, and becomes a stamp only when the
//! package names the files it found.

use std::collections::BTreeSet;

use signex_commands::admission::{RootRole, ScopeRefusal, Subject};
use signex_io::{Confine, EffectScope, OldFile, StoreKey};

use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted};
use crate::app::core::project_id::ProjectId;

/// What one run may clear once its package is written: files it names below
/// `folder`. It is not `Clone`, so a run clears once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClearGrant {
    scope: EffectScope,
    folder: StoreKey,
}

impl ClearGrant {
    /// A grant for the package tests, which run apart from admission.
    #[cfg(test)]
    pub(crate) fn for_effect_tests(scope: EffectScope, folder: StoreKey) -> Self {
        Self { scope, folder }
    }

    /// The stamp that deletes those of `files` that lie below the run's
    /// folder, each by its own key.
    pub(crate) fn for_files(self, files: &[OldFile]) -> Admitted {
        let folder = &self.folder;
        let own: BTreeSet<StoreKey> = files
            .iter()
            .map(|file| &file.key)
            .filter(|key| *key != folder && key.starts_with(folder))
            .cloned()
            .collect();
        Admitted::stamp_clear_outputs(self.scope, own)
    }
}

impl Admission {
    /// The grant to clear `folder` in `project` for a run of `action` by
    /// `subject`.
    ///
    /// # Errors
    ///
    /// `Decided` with the rule when `subject` may not run the job, and
    /// `RootNotBound` while `project` has no recorded bind.
    pub(crate) fn admit_clear(
        &self,
        subject: &Subject,
        action: &Action,
        project: ProjectId,
        folder: StoreKey,
    ) -> Result<ClearGrant, NotAdmitted> {
        let (_, actor) = self.allowed(subject, action, None)?;
        let (root, bind) = self
            .roots
            .project_binding(project)
            .ok_or(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
                RootRole::Project,
            )))?;
        let confine = Confine::new([root.clone()], [root.clone()])
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let epoch = self.roots.epoch();
        let scope = EffectScope::new(subject.origin(), actor.clone(), confine, epoch)
            .held_by(root.clone(), bind);
        Ok(ClearGrant { scope, folder })
    }
}
