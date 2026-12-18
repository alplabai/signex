//! The store roots bound so far, which admission stamps scopes over
//! (write-ledger.md, B7; ADR-0008 D5). A root enters only when its bind
//! completed: when a project opened, a loose document opened, or a run
//! started. Each binding keeps the epoch the store handed out, and a scope
//! is stamped at the newest one, so a job stamped before a root was bound
//! again (a project closed and reopened, a device plugged back in) never
//! reaches the new binding. A binding is never made here at command time.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use signex_commands::admission::ConfineRoots;
use signex_io::{BindEpoch, StoreKey};

use crate::app::core::project_id::ProjectId;

/// One root and the epoch it was bound at.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Binding {
    root: StoreKey,
    epoch: BindEpoch,
}

/// What a bind's completion did to the bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Recorded {
    /// The root is the project's binding now.
    Bound,
    /// The project closed, or a newer bind of it landed first, while this
    /// one ran: the caller releases the root it bound.
    Stale,
}

/// The bound roots of one core instance.
#[derive(Debug, Default)]
pub(crate) struct BoundRoots {
    newest: BindEpoch,
    projects: HashMap<ProjectId, Binding>,
    #[cfg_attr(not(test), expect(dead_code, reason = "read by `confine_roots`"))]
    loose: BTreeMap<StoreKey, BindEpoch>,
    run_folder: Option<StoreKey>,
    allow: BTreeSet<StoreKey>,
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

    /// A bind of `root` for `project` completed at `epoch`. Recorded only
    /// while `is_open` and when no newer bind of the project landed.
    pub(crate) fn project_bound(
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
        self.learn(epoch);
        self.projects.insert(project, Binding { root, epoch });
        Recorded::Bound
    }

    /// `project` closed: its binding goes, and the root to release with it.
    pub(crate) fn project_closed(&mut self, project: ProjectId) -> Option<StoreKey> {
        self.projects.remove(&project).map(|binding| binding.root)
    }

    /// The folder of a document in no project, bound at its trusted open.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "a loose document's open binds its folder in S2")
    )]
    pub(crate) fn loose_bound(&mut self, root: StoreKey, epoch: BindEpoch) {
        self.learn(epoch);
        self.loose.insert(root, epoch);
    }

    /// A run's folder and its allowed roots, bound at its start.
    pub(crate) fn run_bound(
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
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Stage C's save is the first command admitted")
    )]
    pub(crate) fn confine_roots(&self, project: Option<ProjectId>) -> ConfineRoots {
        let store = self
            .projects
            .values()
            .map(|binding| binding.root.clone())
            .chain(self.loose.keys().cloned())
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
