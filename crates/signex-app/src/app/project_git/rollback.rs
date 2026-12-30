//! A branch switch whose rollback failed (#4082): the files it could not
//! restore hold the other branch's bytes. A project owning one of them is
//! behind its files, so no project-wide job mixes an open sheet of one branch
//! with closed sheets of the other.

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Settle the files a failed rollback left behind, `lost` relative to
    /// `root`: every open project owning one is marked behind its files, the
    /// reads already running count as stale, and the clean open documents
    /// among them are read again from disk.
    pub(super) fn settle_unrestored(&mut self, root: &Path, lost: &[PathBuf]) -> Task<Message> {
        settle_unrestored(self, root, lost)
    }
}

fn settle_unrestored(app: &mut Signex, root: &Path, lost: &[PathBuf]) -> Task<Message> {
    if lost.is_empty() {
        return Task::none();
    }
    let owners = projects_owning(app, root, lost);
    app.document_state.mark_projects_behind_disk(owners);
    app.document_state.note_documents_changed();
    app.reload_clean_documents(root, lost)
}

/// The open projects owning a file of `lost`: every one that lists it (a
/// board two projects list is behind disk in both, whichever its tab is
/// in, #4338), the one that reaches it, and the one whose folder holds it.
fn projects_owning(app: &Signex, root: &Path, lost: &[PathBuf]) -> Vec<ProjectId> {
    let d = &app.document_state;
    let mut owners = Vec::new();
    for rel in lost {
        let path = root.join(rel);
        let index = d.ownership_index();
        let listing = (d.projects.iter().enumerate())
            .filter(|(at, _)| index.lists(*at, &path))
            .map(|(_, project)| project.id);
        owners.extend(listing);
        drop(index);
        owners.extend(d.project_of(&path).map(|p| p.id));
        owners.extend(d.project_owning(&path).map(|p| p.id));
    }
    owners
}
