//! A store root's lifecycle as admission grants and records it
//! (write-ledger.md, B7; ADR-0008 D5). Only a person's grant stamps a bind,
//! a release or a rebind, under a root-lifecycle stamp no command can get;
//! a release or rebind is stamped at the epoch of the bind it acts on, so
//! the store touches that bind alone. A binding is recorded only from the
//! `BindCompletion` `perform` hands back.

use signex_commands::admission::{Decision, RootRole, RuleId, ScopeRefusal, Subject};
use signex_io::{BindEpoch, Confine, EffectScope, OriginClass, StoreKey};

use super::bind_completion::{BindCompletion, BindHolder};
use super::bound_roots::Recorded;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted};
use crate::app::core::ports::effect::{Effect, Issued};
use crate::app::core::project_id::ProjectId;

/// What a bind's completion came to.
pub(crate) enum BindRecorded {
    /// The root is the project's binding now.
    Bound,
    /// The store did not bind it; nothing is recorded.
    NotBound,
    /// The completion was issued for another holder: nothing is recorded or
    /// released here, since the bind is that holder's.
    NotThisProjects,
    /// The project closed, its folder moved, or a newer bind of it landed
    /// while this one ran: nothing is recorded, and this releases the bind.
    Stale(Box<Result<Issued, NotAdmitted>>),
}

impl Admission {
    /// The bind of `root` at `subject`'s trusted open, under a
    /// root-lifecycle stamp that reaches that root alone. An agent never
    /// binds a root, so its reach is never widened by a root it named.
    pub(crate) fn issue_bind(
        &self,
        subject: &Subject,
        root: StoreKey,
        holder: BindHolder,
    ) -> Result<Issued, NotAdmitted> {
        let stamp = self.lifecycle_stamp(subject, [root.clone()], self.roots.epoch())?;
        issue(Effect::BindRoot { root, holder }, &stamp)
    }

    /// The rebind of `project`'s root to `to` after a rename the person
    /// authorised, stamped at the epoch of the bind it moves.
    pub(crate) fn issue_rebind(
        &self,
        subject: &Subject,
        project: ProjectId,
        to: StoreKey,
    ) -> Result<Issued, NotAdmitted> {
        let Some((from, epoch)) = self.roots.project_binding(project) else {
            return Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
                RootRole::Project,
            )));
        };
        let from = from.clone();
        let stamp = self.lifecycle_stamp(subject, [from.clone(), to.clone()], epoch)?;
        issue(Effect::RebindRoot { from, to, project }, &stamp)
    }

    /// The root recorded for `project`, if a bind of it was recorded.
    pub(crate) fn project_root(&self, project: ProjectId) -> Option<&StoreKey> {
        self.roots.project_root(project)
    }

    /// Record the bind `completion` of `project`, whose folder's key is now
    /// `current` (`None`: the project closed).
    pub(crate) fn record_project_bind(
        &mut self,
        subject: &Subject,
        project: ProjectId,
        completion: &BindCompletion,
        current: Option<&StoreKey>,
    ) -> BindRecorded {
        if completion.holder() != BindHolder::Project(project) {
            return BindRecorded::NotThisProjects;
        }
        let Some(epoch) = completion.epoch() else {
            return BindRecorded::NotBound;
        };
        let root = completion.root().clone();
        let recorded = if current == Some(&root) {
            self.roots.project_bound(project, root.clone(), epoch, true)
        } else {
            Recorded::Stale
        };
        match recorded {
            Recorded::Bound => BindRecorded::Bound,
            Recorded::Stale => {
                self.roots.owe_release(root.clone(), epoch);
                BindRecorded::Stale(Box::new(self.stamp_owed_release(subject, root, epoch)))
            }
        }
    }

    /// `project` closed: release its bind (its root, and the release), or
    /// `None` when no bind of it was recorded. Its root leaves every confine
    /// at once. A release `subject` may not stamp stays owed (out of every
    /// confine, still held by the store) until [`Self::retry_owed_releases`]
    /// stamps it, so the bind is never left held with nothing naming it.
    pub(crate) fn close_project_root(
        &mut self,
        subject: &Subject,
        project: ProjectId,
    ) -> Option<(StoreKey, Result<Issued, NotAdmitted>)> {
        let (root, epoch) = self.roots.begin_closing(project)?;
        Some((root.clone(), self.stamp_owed_release(subject, root, epoch)))
    }

    /// Stamp every release still owed that `subject` may stamp now; those
    /// stay owed that it may not. Each owed root, and its release.
    pub(crate) fn retry_owed_releases(
        &mut self,
        subject: &Subject,
    ) -> Vec<(StoreKey, Result<Issued, NotAdmitted>)> {
        self.roots
            .owed_releases()
            .into_iter()
            .map(|(root, epoch)| (root.clone(), self.stamp_owed_release(subject, root, epoch)))
            .collect()
    }

    /// Whether a release of a bind of `root` is still owed: a new bind of
    /// `root` waits until it is stamped.
    pub(crate) fn is_release_owed(&self, root: &StoreKey) -> bool {
        self.roots.is_release_owed(root)
    }

    /// The release of the owed bind of `root` at `epoch`, owed no longer
    /// once it is stamped.
    fn stamp_owed_release(
        &mut self,
        subject: &Subject,
        root: StoreKey,
        epoch: BindEpoch,
    ) -> Result<Issued, NotAdmitted> {
        let release = self.issue_release(subject, root.clone(), epoch);
        if release.is_ok() {
            self.roots.released(&root, epoch);
        }
        release
    }

    /// Record a run's folder and allowed roots, bound at its start.
    ///
    /// # Errors
    ///
    /// The completion the store did not bind; nothing is recorded.
    pub(crate) fn record_run_binds<'a>(
        &mut self,
        run: &'a BindCompletion,
        allow: &'a [BindCompletion],
    ) -> Result<(), &'a BindCompletion> {
        let mut newest = BindEpoch::NONE;
        for completion in std::iter::once(run).chain(allow) {
            if completion.holder() != BindHolder::Run {
                return Err(completion);
            }
            newest = newest.max(completion.epoch().ok_or(completion)?);
        }
        let allow = allow.iter().map(|completion| completion.root().clone());
        self.roots.run_bound(run.root().clone(), allow, newest);
        Ok(())
    }

    /// The release of the bind of `root` made at `epoch`.
    fn issue_release(
        &self,
        subject: &Subject,
        root: StoreKey,
        epoch: BindEpoch,
    ) -> Result<Issued, NotAdmitted> {
        let stamp = self.lifecycle_stamp(subject, [root.clone()], epoch)?;
        issue(Effect::ReleaseRoot(root), &stamp)
    }

    /// A person's root-lifecycle stamp over `roots` at `epoch`.
    pub(super) fn lifecycle_stamp<const N: usize>(
        &self,
        subject: &Subject,
        roots: [StoreKey; N],
        epoch: BindEpoch,
    ) -> Result<Admitted, NotAdmitted> {
        self.subject_step(subject)
            .map_err(|rule| NotAdmitted::Decided(Decision::deny(rule)))?;
        let (OriginClass::Person, Some(actor)) = (subject.origin(), subject.actor()) else {
            return Err(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
        };
        let confine = Confine::new(roots.clone(), roots)
            .map_err(|error| NotAdmitted::Scope(ScopeRefusal::Confine(error)))?;
        let scope = EffectScope::new(OriginClass::Person, actor.clone(), confine, epoch);
        Ok(Admitted::stamp_root_lifecycle(scope))
    }
}

fn issue(effect: Effect, stamp: &Admitted) -> Result<Issued, NotAdmitted> {
    effect
        .issue(stamp)
        .map_err(|rule| NotAdmitted::Decided(Decision::deny(rule)))
}
