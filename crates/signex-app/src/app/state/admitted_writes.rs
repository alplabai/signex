//! What a run may write, and which documents it changed (ADR-0008 D10): the
//! comparison behind the check after a command's run
//! (`command/request/write_check.rs`). It reads the revisions the tracker
//! keeps (`state/revisions.rs`) and changes none of them.
//!
//! It sees a change that moves a revision, and nothing else. A file written
//! straight to disk moves none, an edit of a closed job, notebook or diagram
//! file included, so the lists here can be empty after a run that wrote. Nor
//! does it see a run mark a held document changed, with no step of its
//! engine, when that document had a change the tracker counted in the same
//! run: the two moves of the revision cannot be told apart.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_commands::write_footprint::WriteFootprint;

use super::DocumentState;
use super::document_kinds::{HeldState, tracked_kinds};

/// The documents a run was admitted to write, and where the revisions stood
/// before it: taken before the run.
#[derive(Debug)]
pub(crate) struct AdmittedWrites {
    class: WriteFootprint,
    /// The document the call names, or the one the shell filled in.
    named: Option<PathBuf>,
    /// The project file of its project.
    project: Option<PathBuf>,
    /// The board that project links; held for the linked-board class only.
    board: Option<PathBuf>,
    /// Every revision above this was given out after the run began.
    mark: u64,
    /// Held documents whose last change the tracker had not counted yet when
    /// the run began: that change is not the run's.
    uncounted: Vec<(PathBuf, HeldState)>,
}

/// The documents a run changed, each list sorted.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Written {
    /// Those its class covers.
    pub(crate) inside: Vec<PathBuf>,
    /// Those it does not.
    pub(crate) outside: Vec<PathBuf>,
}

impl DocumentState {
    /// What a run of a command of `class` on `named` may write, before it
    /// runs. With no `named` document the class covers none.
    pub(crate) fn admitted_writes(
        &self,
        class: WriteFootprint,
        named: Option<PathBuf>,
    ) -> AdmittedWrites {
        let owner = named.as_deref().and_then(|path| self.project_of(path));
        let board = owner
            .filter(|_| class == WriteFootprint::NamedAndLinkedBoard)
            .and_then(|project| {
                let file = project.data.pcb_file.as_deref()?.trim();
                (!file.is_empty()).then(|| project.dir().join(file))
            });
        AdmittedWrites {
            class,
            project: owner.map(|project| project.path.clone()),
            board,
            named,
            mark: signex_engine::latest_revision(),
            uncounted: self.uncounted_states(),
        }
    }

    /// The documents changed since `admitted` was taken, told apart by
    /// whether its class covers them.
    pub(crate) fn written_since(&self, admitted: &AdmittedWrites) -> Written {
        let (inside, outside) = (self.changed_since(admitted).into_iter())
            .partition(|path| self.is_admitted(admitted, path));
        Written { inside, outside }
    }

    fn changed_since(&self, admitted: &AdmittedWrites) -> BTreeSet<PathBuf> {
        let counted = (self.dirty_docs.revisions.iter())
            .filter(|(_, (_, revision))| *revision > admitted.mark)
            .map(|(path, _)| path.clone());
        let uncounted = self.uncounted_states().into_iter().map(|(path, _)| path);
        let changed_before = |path: &Path| {
            (admitted.uncounted.iter())
                .any(|(held, state)| held == path && self.held_state(path) == Some(*state))
        };
        // Its revision rose and the tracker has not counted the earlier change
        // yet, so the run itself marked it changed.
        let marked = |path: &Path| self.held_state(path).as_ref() != self.dirty_docs.seen.get(path);
        (counted.filter(|path| !changed_before(path) || marked(path)))
            .chain(uncounted.filter(|path| !changed_before(path)))
            .collect()
    }

    fn is_admitted(&self, admitted: &AdmittedWrites, path: &Path) -> bool {
        if admitted.named.as_deref() == Some(path) {
            return true;
        }
        match admitted.class {
            WriteFootprint::NamedDocument => false,
            WriteFootprint::NamedAndLinkedBoard => admitted.board.as_deref() == Some(path),
            WriteFootprint::WholeProject => {
                admitted.project.is_some() && self.project_file_of(path) == admitted.project
            }
        }
    }

    /// The project file of the project `path` belongs to: now, or when it
    /// last changed if no open project owns it any more.
    fn project_file_of(&self, path: &Path) -> Option<PathBuf> {
        let last = || (self.dirty_docs.revisions.get(path)).and_then(|(owner, _)| owner.clone());
        (self.project_of(path).map(|project| project.path.clone())).or_else(last)
    }

    /// The held documents in a state the tracker has not counted yet.
    fn uncounted_states(&self) -> Vec<(PathBuf, HeldState)> {
        let seen = &self.dirty_docs.seen;
        (tracked_kinds())
            .flat_map(|kind| kind.states(self))
            .filter(|(path, state)| seen.get(*path) != Some(state))
            .map(|(path, state)| (path.clone(), state))
            .collect()
    }
}
