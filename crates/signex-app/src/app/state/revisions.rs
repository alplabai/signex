//! Document revisions (ADR-0008 D7, D10): what a consent ticket hashes. A
//! document's revision moves on every change of its content and on nothing
//! else, and never returns to an earlier value. Opening or closing it moves
//! nothing, and a closed document keeps its last revision, so the footprint
//! of a project is the same whichever of its documents are loaded.
//!
//! Two feeds move it: the paths that change a document's content call
//! [`DocumentState::note_document_changed`] (a dirty mark, a project history
//! step, a board step or restore, a notebook or block diagram edit, a
//! discard), and [`DocumentState::track_document_revisions`] turns any new
//! state of a held sheet's engine or a library draft into a change, whatever
//! path made it. The tracker fails closed: only an open marked by
//! [`DocumentState::note_document_opened`] is not a change. So Save As and
//! rename, which move a held document to a new path, change the document at
//! that path. An id repair (`document_ids/reconcile.rs`) is not a change:
//! the content is the same, and the tracker does not see the new id.

use std::path::{Path, PathBuf};

use super::DocumentState;
use crate::app::core::ports::admission::FootprintRevision;

impl DocumentState {
    /// The content of the document at `path` changed, dirty or clean again:
    /// its revision moves to a value it never had, kept with the project it
    /// belongs to now (or, when that is unknown now, the one it belonged to).
    /// A footprint that belongs to no project now stays with the one it
    /// belonged to only if that project has closed: an open project that no
    /// longer owns it gives the answer of one that never did (#3831).
    pub(crate) fn note_document_changed(&mut self, path: &Path) {
        let owner = self.project_of(path).map(|project| project.path.clone());
        let is_footprint = super::footprint_owner::is_footprint_path(path);
        let projects = &self.projects;
        let keeps = |old: &PathBuf| !is_footprint || !projects.iter().any(|p| &p.path == old);
        let revisions = &mut self.dirty_docs.revisions;
        let entry = revisions.entry(path.to_path_buf()).or_insert((None, 0));
        entry.0 = owner.or_else(|| entry.0.take().filter(keeps));
        entry.1 = signex_engine::next_revision();
    }

    /// The revision of the document at `path`; `None` when it has not
    /// changed since boot. Call [`Self::track_document_revisions`] first to
    /// count an engine or draft step of the current update.
    pub(crate) fn document_revision(&self, path: &Path) -> Option<u64> {
        (self.dirty_docs.revisions.get(path)).map(|(_, revision)| *revision)
    }

    /// The revision of the document at `path` as a change list reads it now
    /// (#4285), whatever kind it is: [`Self::document_revision`], except in
    /// the update that made a step of a held engine or draft the tracker has
    /// not counted yet, where that step's own revision (a value no other
    /// state had) stands for it.
    pub(crate) fn revision_now(&self, path: &Path) -> Option<u64> {
        match self.held_state(path) {
            Some(state) if self.dirty_docs.seen.get(path) != Some(&state) => Some(state.1),
            _ => self.document_revision(path),
        }
    }

    /// Whether an engine or a library draft is held at `path`.
    pub(crate) fn holds_document(&self, path: &Path) -> bool {
        self.held_state(path).is_some()
    }

    /// The document at `path`, held by nothing before, was just read from
    /// its file and installed: what it holds is its file, no change. The
    /// tracker starts from this state, so a step after it, in this update or
    /// a later one, is a change. Only the open paths call this.
    pub(crate) fn note_document_opened(&mut self, path: &Path) {
        if let Some(state) = self.held_state(path) {
            self.dirty_docs.seen.insert(path.to_path_buf(), state);
        }
    }

    /// Every held sheet or library draft whose state is not the one the
    /// tracker last saw or was given by an open is changed: a step of its
    /// engine or draft, and a new engine or draft at the path (a restore, a
    /// reload, a tabless install for a project edit, a rename). A closed
    /// document leaves the tracker, so opening it again is an open. Run at
    /// the end of every update and before a consent ticket's hash.
    pub(crate) fn track_document_revisions(&mut self) {
        let seen = &self.dirty_docs.seen;
        let changed: Vec<(PathBuf, (u64, u64))> = (self.held_states())
            .filter(|(path, state)| seen.get(*path) != Some(state))
            .map(|(path, state)| (path.clone(), state))
            .collect();
        let (engines, footprints, symbols) =
            (&self.engines, &self.footprint_editors, &self.symbol_editors);
        self.dirty_docs.seen.retain(|path, _| {
            engines.contains_key(path)
                || footprints.contains_key(path)
                || symbols.contains_key(path)
        });
        for (path, state) in changed {
            self.dirty_docs.seen.insert(path.clone(), state);
            self.note_document_changed(&path);
        }
    }

    /// What the tracker compares of each held document: a sheet's engine
    /// instance and revision, a draft's revision (instance `0`; a draft
    /// starts at a value no draft had, so a new draft is a new state).
    fn held_states(&self) -> impl Iterator<Item = (&PathBuf, (u64, u64))> {
        let sheets = (self.engines.iter()).map(|(p, e)| (p, (e.instance_id(), e.revision())));
        let footprints = (self.footprint_editors.iter()).map(|(p, e)| (p, (0, e.draft.revision())));
        let symbols = (self.symbol_editors.iter()).map(|(p, e)| (p, (0, e.draft.revision())));
        sheets.chain(footprints).chain(symbols)
    }

    fn held_state(&self, path: &Path) -> Option<(u64, u64)> {
        let sheet = self
            .engines
            .get(path)
            .map(|e| (e.instance_id(), e.revision()));
        let footprint = || {
            self.footprint_editors
                .get(path)
                .map(|e| (0, e.draft.revision()))
        };
        let symbol = || {
            self.symbol_editors
                .get(path)
                .map(|e| (0, e.draft.revision()))
        };
        sheet.or_else(footprint).or_else(symbol)
    }

    /// A read of the document at `path` started; `over_held` when it drops
    /// content the document held (a notebook read again): that drop is a
    /// change now, and the content the read brings is another when it lands.
    pub(crate) fn note_read_started(&mut self, path: &Path, over_held: bool) {
        if over_held {
            self.note_document_changed(path);
            self.dirty_docs.rereads.insert(path.to_path_buf());
        } else {
            self.dirty_docs.rereads.remove(path);
        }
    }

    /// The read of `path` landed: content it brings over content held before
    /// it is a change; a first read is an open.
    pub(crate) fn note_read_landed(&mut self, path: &Path) {
        if self.dirty_docs.rereads.remove(path) {
            self.note_document_changed(path);
        }
    }

    /// Every document of the project whose file is `project` (`None`: the
    /// documents of no project) that changed since boot, loaded or not, with
    /// its revision. A document never changed is absent: what it holds is
    /// what was there when the app read it.
    pub(crate) fn footprint_revisions(&self, project: Option<&Path>) -> Vec<FootprintRevision> {
        (self.dirty_docs.revisions.iter())
            .filter(|(_, (owner, _))| owner.as_deref() == project)
            .map(|(path, (_, revision))| (path.clone(), *revision))
            .collect()
    }
}
