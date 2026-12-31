//! The open project a `document` operand names: one rule for every command
//! that acts on a project through one of its documents (Update PCB, New PCB,
//! Back Annotate, the board against the schematic, the priced BOM, the
//! Rules and Project tab commands).

use std::path::Path;

use super::DocumentTarget;
use super::entries::{DocumentEntry, DocumentKind};
use crate::app::Signex;
use crate::app::state::{DocumentState, LoadedProject};

/// Why a `document` operand names no open project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoProjectNamed {
    /// The operand names no document; the reason in words.
    Unresolved(String),
    /// The document, by its name, is in no open project.
    NotInProject(String),
}

impl NoProjectNamed {
    /// The reason in words, for a refusal that has no catalog line of its own.
    pub(crate) fn english(&self) -> String {
        match self {
            Self::Unresolved(why) => why.clone(),
            Self::NotInProject(name) => format!("{name} is not part of an open project"),
        }
    }
}

impl Signex {
    /// [`DocumentState::project_of_entry`] of the document `target` names.
    pub(crate) fn project_named(
        &self,
        target: &DocumentTarget,
    ) -> Result<&LoadedProject, NoProjectNamed> {
        let entry = self
            .resolve_document_target(target)
            .map_err(NoProjectNamed::Unresolved)?;
        self.document_state.project_of_entry(&entry)
    }
}

impl DocumentState {
    /// The open project `entry` names: the project file itself; else the
    /// project that owns the document (`owning_project`: its tab's project
    /// when that project lists it, else the first loaded that does, #4338),
    /// then the project that lists it (a board by its `pcb_file`).
    pub(crate) fn project_of_entry(
        &self,
        entry: &DocumentEntry,
    ) -> Result<&LoadedProject, NoProjectNamed> {
        let found = match (entry.kind, entry.path.as_deref()) {
            (DocumentKind::Project, Some(path)) => self.projects.iter().find(|p| p.path == path),
            (kind, Some(path)) => self.owning_project(path).or_else(|| {
                (kind == DocumentKind::Pcb)
                    .then(|| self.board_project(path, None))
                    .flatten()
            }),
            (_, None) => None,
        };
        let found = found.or_else(|| {
            let listed = entry.project.as_ref()?;
            self.projects.iter().find(|p| p.path == listed.path)
        });
        found.ok_or_else(|| NoProjectNamed::NotInProject(entry.name.clone()))
    }

    /// The project that owns the document at `path`:
    /// [`Self::open_document_project`] (its tab's when that project lists
    /// it, else the first that owns it), else its tab's, else the one whose
    /// folder holds it.
    pub(crate) fn owning_project(&self, path: &Path) -> Option<&LoadedProject> {
        // The one rule (#4338); a tab of a project that lists no copy of the
        // document, then the folder holding it, only where no project owns it.
        let tab_project = || {
            (self.tabs.iter())
                .find(|tab| tab.path == path)
                .and_then(|tab| tab.project_id)
                .and_then(|id| self.project_by_id(id))
        };
        self.open_document_project(path)
            .or_else(tab_project)
            .or_else(|| self.project_for_path(path))
    }
}

#[cfg(test)]
#[path = "project_named_tests.rs"]
mod tests;
