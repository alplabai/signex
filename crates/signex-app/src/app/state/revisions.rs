//! Document revisions (ADR-0008 D7, D10): what a consent ticket hashes. A
//! document's revision moves on every change of its content and on nothing
//! else, and never returns to an earlier value. Opening or closing it moves
//! nothing, and a closed document keeps its last revision, so the footprint
//! of a project is the same whichever of its documents are loaded.
//!
//! Two feeds move it: the paths that change a document's content call
//! [`DocumentState::note_document_changed`] (a dirty mark, a project history
//! step, a board step, a restore or reload, a notebook or block diagram
//! edit, a discard), and [`DocumentState::track_document_revisions`] turns a
//! step of a held sheet's engine or a library draft into a change, whatever
//! path made it.

use std::path::{Path, PathBuf};

use super::DocumentState;
use crate::app::core::ports::admission::FootprintRevision;

impl DocumentState {
    /// The content of the document at `path` changed, dirty or clean again:
    /// its revision moves to a value it never had, kept with the project it
    /// belongs to now (or, when that is unknown now, the one it belonged to).
    pub(crate) fn note_document_changed(&mut self, path: &Path) {
        let owner = self.project_of(path).map(|project| project.path.clone());
        let revisions = &mut self.dirty_docs.revisions;
        let entry = revisions.entry(path.to_path_buf()).or_insert((None, 0));
        entry.0 = owner.or_else(|| entry.0.take());
        entry.1 = signex_engine::next_revision();
    }

    /// A held sheet's engine stepped, or a library draft changed, since the
    /// tracker last looked: that is a change of the document. A new engine
    /// or draft for a path is an open (or a restore, which notes its own
    /// change), not a change. Run at the end of every update and before a
    /// consent ticket's hash.
    pub(crate) fn track_document_revisions(&mut self) {
        let seen = &mut self.dirty_docs.seen;
        let mut changed: Vec<PathBuf> = Vec::new();
        for (path, engine) in &self.engines {
            let now = (engine.instance_id(), engine.revision());
            let was = seen.insert(path.clone(), now);
            if was.is_some_and(|(instance, revision)| instance == now.0 && revision != now.1) {
                changed.push(path.clone());
            }
        }
        // A draft's revision is 0 until its first change, and every change
        // gives it a value no draft had before.
        let footprints = (self.footprint_editors.iter()).map(|(p, e)| (p, e.draft.revision()));
        let symbols = (self.symbol_editors.iter()).map(|(p, e)| (p, e.draft.revision()));
        for (path, revision) in footprints.chain(symbols) {
            let was = seen.insert(path.clone(), (0, revision));
            if revision != 0 && was != Some((0, revision)) {
                changed.push(path.clone());
            }
        }
        for path in changed {
            self.note_document_changed(&path);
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
