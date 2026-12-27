//! A store root's lifecycle as admission grants and records it
//! (write-ledger.md, B7; ADR-0008 D5). Only a person's grant stamps a bind,
//! a release or a rebind, under a root-lifecycle stamp no command can get;
//! a release or rebind is stamped at the epoch of the bind it acts on, so
//! the store touches that bind alone. A binding is recorded only from the
//! `BindCompletion` `perform` hands back.

use signex_commands::admission::{Decision, RootRole, RuleId, ScopeRefusal, Subject};
use signex_io::{BindEpoch, BindRefusal, Confine, EffectScope, OriginClass, StoreKey};

use super::bind_completion::{BindCompletion, BindHolder};
use super::bound_roots::Recorded;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted};
use crate::app::core::ports::effect::{Effect, IssueRefused, Issued};
use crate::app::core::project_id::ProjectId;

/// What a bind's completion came to.
pub(crate) enum BindRecorded {
    /// The root is the project's binding now.
    Bound,
    /// The store did not bind it; nothing is recorded.
    NotBound,
    /// The completion was issued for another holder: nothing is recorded,
    /// and a bind it made is released, since nothing else records it.
    NotThisProjects(Option<Box<OwedRelease>>),
    /// The project closed, its folder moved, or a newer bind of it landed
    /// while this one ran: nothing is recorded, and this releases the bind.
    Stale(Box<OwedRelease>),
}

/// The release of the bind of `root` at `epoch`, owed until the store
/// answers it ([`Admission::release_completed`]).
pub(crate) struct OwedRelease {
    pub(crate) root: StoreKey,
    pub(crate) epoch: BindEpoch,
    /// The stamped release, or why it could not be stamped (it stays owed).
    pub(crate) release: Result<Issued, NotAdmitted>,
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

    /// Why the store refused the last bind of the open `project`, if it did.
    pub(crate) fn project_refusal(&self, project: ProjectId) -> Option<&BindRefusal> {
        self.roots.project_refusal(project)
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
        let Some(epoch) = completion.epoch() else {
            return if completion.holder() == BindHolder::Project(project) {
                if let (Some(refusal), Some(_)) = (completion.refusal(), current) {
                    self.roots.project_refused(project, refusal.clone());
                }
                BindRecorded::NotBound
            } else {
                BindRecorded::NotThisProjects(None)
            };
        };
        let root = completion.root().clone();
        let recorded = if completion.holder() != BindHolder::Project(project) {
            None
        } else if current == Some(&root) {
            Some(self.roots.project_bound(project, root.clone(), epoch, true))
        } else {
            Some(Recorded::Stale)
        };
        if recorded == Some(Recorded::Bound) {
            return BindRecorded::Bound;
        }
        self.roots.owe_release(root.clone(), epoch);
        let release = Box::new(self.stamp_owed_release(subject, root, epoch));
        match recorded {
            None => BindRecorded::NotThisProjects(Some(release)),
            Some(_) => BindRecorded::Stale(release),
        }
    }

    /// `project` closed: release its bind, or `None` when no bind of it was
    /// recorded. Its root leaves every confine at once. A release `subject`
    /// may not stamp stays owed (out of every confine, still held by the
    /// store) until [`Self::retry_owed_releases`] stamps it, so the bind is
    /// never left held with nothing naming it.
    pub(crate) fn close_project_root(
        &mut self,
        subject: &Subject,
        project: ProjectId,
    ) -> Option<OwedRelease> {
        let (root, epoch) = self.roots.begin_closing(project)?;
        Some(self.stamp_owed_release(subject, root, epoch))
    }

    /// Stamp every release still owed and not running that `subject` may
    /// stamp now; those stay owed that it may not.
    pub(crate) fn retry_owed_releases(&mut self, subject: &Subject) -> Vec<OwedRelease> {
        self.roots
            .owed_releases()
            .into_iter()
            .map(|(root, epoch)| self.stamp_owed_release(subject, root, epoch))
            .collect()
    }

    /// Whether a release of a bind of `root` is still owed and not running:
    /// a new bind of `root` waits until it is stamped.
    pub(crate) fn is_release_owed(&self, root: &StoreKey) -> bool {
        self.roots.is_release_owed(root)
    }

    /// The store answered the release of the bind of `root` at `epoch`: it
    /// is owed no longer.
    pub(crate) fn release_completed(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.roots.released(root, epoch);
    }

    /// The release of the bind of `root` at `epoch` did not complete: it
    /// stays owed, and the next retry stamps it again.
    pub(crate) fn release_failed(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.roots.release_failed(root, epoch);
    }

    /// The release of the owed bind of `root` at `epoch`, running (not
    /// stamped again) once it is stamped, owed until the store answers it.
    pub(super) fn stamp_owed_release(
        &mut self,
        subject: &Subject,
        root: StoreKey,
        epoch: BindEpoch,
    ) -> OwedRelease {
        let release = self.issue_release(subject, root.clone(), epoch);
        if release.is_ok() {
            self.roots.release_running(&root, epoch);
        }
        OwedRelease {
            root,
            epoch,
            release,
        }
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
    effect.issue(stamp).map_err(|refused| match refused {
        IssueRefused::Rule(rule) => NotAdmitted::Decided(Decision::deny(rule)),
        IssueRefused::OutsideTarget(_) => NotAdmitted::Issue(refused),
    })
}
