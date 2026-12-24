//! The store roots bound so far, which admission stamps scopes over
//! (write-ledger.md, B7; ADR-0008 D5). A root enters only when its bind
//! completed: when a project opened, a loose document opened, or a run
//! started. Each binding keeps the epoch the store handed out, and a scope
//! is stamped at the newest one, so a job stamped before a root was bound
//! again (a project closed and reopened, a device plugged back in) never
//! reaches the new binding. A binding is never made here at command time.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use signex_commands::admission::ConfineRoots;
use signex_io::{BindEpoch, BindRefusal, StoreKey};

use crate::app::core::project_id::ProjectId;

/// One root and the epoch it was bound at.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Binding {
    root: StoreKey,
    epoch: BindEpoch,
}

/// What a bind's completion did to the bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Recorded {
    /// The root is the project's binding now.
    Bound,
    /// The project closed, or a newer bind of it landed first, while this
    /// one ran: the caller releases the root it bound.
    Stale,
}

/// Where the bind of a loose folder stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LooseBind {
    /// Handed to its worker, the store's answer not back.
    Running,
    /// Bound at this epoch.
    Bound(BindEpoch),
    /// Not bound: the store's reason, or none when it gave no answer.
    Refused(Option<BindRefusal>),
}

/// The bound roots of one core instance. Read by the crate; changed only by
/// admission, from the completions `perform` hands back.
#[derive(Debug, Default)]
pub(crate) struct BoundRoots {
    newest: BindEpoch,
    projects: HashMap<ProjectId, Binding>,
    /// Why the store refused the last bind of an open project, until one
    /// succeeds or the project closes: what a refused save says.
    refused: HashMap<ProjectId, BindRefusal>,
    /// The folders of documents in no open project (`loose_roots.rs`).
    loose: BTreeMap<StoreKey, LooseBind>,
    run_folder: Option<StoreKey>,
    allow: BTreeSet<StoreKey>,
    /// Closed projects' binds whose release is still owed: out of every
    /// confine, held by the store until their release completes.
    closing: Vec<OwedBind>,
}

/// A bind whose release is owed, and whether that release is running now
/// (stamped, the store's answer not back yet).
#[derive(Debug, Clone, PartialEq, Eq)]
struct OwedBind {
    root: StoreKey,
    epoch: BindEpoch,
    is_running: bool,
}

impl BoundRoots {
    /// The epoch scopes are stamped at: the newest bind learned.
    pub(crate) fn epoch(&self) -> BindEpoch {
        self.newest
    }

    /// The root bound for `project`.
    pub(crate) fn project_root(&self, project: ProjectId) -> Option<&StoreKey> {
        self.projects.get(&project).map(|binding| &binding.root)
    }

    /// The root bound for `project` and the epoch of that bind.
    pub(super) fn project_binding(&self, project: ProjectId) -> Option<(&StoreKey, BindEpoch)> {
        self.projects
            .get(&project)
            .map(|binding| (&binding.root, binding.epoch))
    }

    /// A bind of `root` for `project` completed at `epoch`. Recorded only
    /// while `is_open` and when no newer bind of the project landed. An
    /// older bind it replaces is owed its release, so no holder is left
    /// with nothing naming it (one the store already dropped, a rebind's
    /// `from`, answers that it was not held).
    pub(super) fn project_bound(
        &mut self,
        project: ProjectId,
        root: StoreKey,
        epoch: BindEpoch,
        is_open: bool,
    ) -> Recorded {
        let newer = self
            .projects
            .get(&project)
            .is_some_and(|held| held.epoch > epoch);
        if !is_open || newer {
            return Recorded::Stale;
        }
        self.refused.remove(&project);
        self.learn(epoch);
        if let Some(replaced) = self.projects.insert(project, Binding { root, epoch })
            && replaced.epoch != epoch
        {
            self.owe_release(replaced.root, replaced.epoch);
        }
        Recorded::Bound
    }

    /// The store refused a bind or rebind of the open `project`.
    pub(super) fn project_refused(&mut self, project: ProjectId, refusal: BindRefusal) {
        self.refused.insert(project, refusal);
    }

    /// Why the last bind of `project` was refused, if it was.
    pub(super) fn project_refusal(&self, project: ProjectId) -> Option<&BindRefusal> {
        self.refused.get(&project)
    }

    /// `project` closed: its binding leaves every confine at once and waits
    /// as a release still owed until [`Self::released`]. The root and the
    /// epoch of its bind.
    pub(super) fn begin_closing(&mut self, project: ProjectId) -> Option<(StoreKey, BindEpoch)> {
        self.refused.remove(&project);
        let binding = self.projects.remove(&project)?;
        self.owe_release(binding.root.clone(), binding.epoch);
        Some((binding.root, binding.epoch))
    }

    /// The bind of `root` at `epoch` is to be released (its project closed,
    /// or it landed stale): owed until [`Self::released`].
    pub(super) fn owe_release(&mut self, root: StoreKey, epoch: BindEpoch) {
        self.closing.push(OwedBind {
            root,
            epoch,
            is_running: false,
        });
    }

    /// The release of the bind of `root` at `epoch` was stamped and runs:
    /// still owed, but not stamped again while it runs.
    pub(super) fn release_running(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.set_running(root, epoch, true);
    }

    /// The release of the bind of `root` at `epoch` did not complete: owed,
    /// and stamped again at the next retry.
    pub(super) fn release_failed(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.set_running(root, epoch, false);
    }

    /// The store answered the release of the bind of `root` at `epoch`: it
    /// is owed no longer.
    pub(super) fn released(&mut self, root: &StoreKey, epoch: BindEpoch) {
        self.closing
            .retain(|owed| !(owed.root == *root && owed.epoch == epoch));
    }

    /// The releases still owed and not running: binds whose release could
    /// not be stamped yet, or did not complete. No confine reaches them.
    pub(super) fn owed_releases(&self) -> Vec<(StoreKey, BindEpoch)> {
        self.closing
            .iter()
            .filter(|owed| !owed.is_running)
            .map(|owed| (owed.root.clone(), owed.epoch))
            .collect()
    }

    /// Whether a release of a bind of `root` is still owed and not running.
    pub(super) fn is_release_owed(&self, root: &StoreKey) -> bool {
        self.closing
            .iter()
            .any(|owed| !owed.is_running && owed.root == *root)
    }

    fn set_running(&mut self, root: &StoreKey, epoch: BindEpoch, is_running: bool) {
        for owed in &mut self.closing {
            if owed.root == *root && owed.epoch == epoch {
                owed.is_running = is_running;
            }
        }
    }

    /// The folder of a document in no project, bound at its trusted open.

    pub(super) fn loose_bound(&mut self, root: StoreKey, epoch: BindEpoch) {
        self.learn(epoch);
        self.loose.insert(root, LooseBind::Bound(epoch));
    }

    /// The state of the loose `folder`, while anything needs it.
    pub(super) fn loose(&self, folder: &StoreKey) -> Option<&LooseBind> {
        self.loose.get(folder)
    }

    /// The loose folders something needs, in any state.
    pub(super) fn loose_folders(&self) -> impl Iterator<Item = &StoreKey> {
        self.loose.keys()
    }

    /// The loose `folder` is being bound, or was not bound.
    pub(super) fn set_loose(&mut self, folder: StoreKey, state: LooseBind) {
        self.loose.insert(folder, state);
    }

    /// Nothing needs the loose `folder` any more: it leaves every confine
    /// at once. The epoch of its bind, whose release is owed now.
    pub(super) fn begin_closing_loose(&mut self, folder: &StoreKey) -> Option<BindEpoch> {
        let LooseBind::Bound(epoch) = self.loose.remove(folder)? else {
            return None;
        };
        self.owe_release(folder.clone(), epoch);
        Some(epoch)
    }

    /// The loose folders bound now: only these enter a confine.
    fn loose_bound_roots(&self) -> impl Iterator<Item = &StoreKey> {
        self.loose
            .iter()
            .filter(|(_, state)| matches!(state, LooseBind::Bound(_)))
            .map(|(root, _)| root)
    }

    /// A run's folder and its allowed roots, bound at its start.
    pub(super) fn run_bound(
        &mut self,
        run_folder: StoreKey,
        allow: impl IntoIterator<Item = StoreKey>,
        epoch: BindEpoch,
    ) {
        self.learn(epoch);
        self.run_folder = Some(run_folder);
        self.allow.extend(allow);
    }

    /// The roots a confine for a call on `project` is made of.
    pub(crate) fn confine_roots(&self, project: Option<ProjectId>) -> ConfineRoots {
        let store = self
            .projects
            .values()
            .map(|binding| binding.root.clone())
            .chain(self.loose_bound_roots().cloned())
            .chain(self.run_folder.iter().cloned())
            .chain(self.allow.iter().cloned())
            .collect();
        ConfineRoots {
            store,
            project: project.and_then(|id| self.project_root(id).cloned()),
            allow: self.allow.clone(),
            run_folder: self.run_folder.clone(),
        }
    }

    fn learn(&mut self, epoch: BindEpoch) {
        self.newest = self.newest.max(epoch);
    }
}
