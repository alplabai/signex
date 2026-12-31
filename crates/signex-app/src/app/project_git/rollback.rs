//! What a refused branch switch leaves behind. It may have written files and
//! put them back, so what was read meanwhile can be of both branches (#4445).
//! When its rollback failed (#4082), the files it could not restore hold the
//! other branch's bytes. A project owning one of them is behind its files, so
//! no project-wide job mixes an open sheet of one branch with closed sheets
//! of the other.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_vcs::change::SwitchRefusal;

use super::SwitchDone;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Release the guard of a refused switch. The reads and net index builds
    /// that ran over it count as stale, whatever the reason: a refusal does
    /// not say whether files were written for a moment. Only a file that was
    /// not restored marks its project or its open document as behind.
    pub(super) fn settle_refused_switch(&mut self, refusal: &SwitchRefusal) -> Task<Message> {
        settle_refused_switch(self, refusal)
    }
}

fn settle_refused_switch(app: &mut Signex, refusal: &SwitchRefusal) -> Task<Message> {
    let Some(root) = app.document_state.branch_switch.clone() else {
        return Task::none();
    };
    // By the same default-deny rule as a landing (#3076).
    let mut unrestored = None;
    if let SwitchRefusal::NotRestored(lost) = refusal {
        let done = SwitchDone {
            root: root.clone(),
            branch: String::new(),
            changed: lost.iter().map(PathBuf::from).collect(),
            reopen: Vec::new(),
            projects: Vec::new(),
        };
        app.mark_projects_behind_switch(&done);
        unrestored = Some(done.changed);
    }
    app.document_state.branch_switch = None;
    app.document_state.note_documents_changed();
    app.net_index_files_changed(&root);
    unrestored.map_or_else(Task::none, |lost| settle_unrestored(app, &root, &lost))
}

/// Settle the files a failed rollback left behind, `lost` relative to
/// `root`: every open project owning one is marked behind its files, and the
/// clean open documents among them are read again from disk.
fn settle_unrestored(app: &mut Signex, root: &Path, lost: &[PathBuf]) -> Task<Message> {
    if lost.is_empty() {
        return Task::none();
    }
    let owners = projects_owning(app, root, lost);
    app.document_state.mark_projects_behind_disk(owners);
    app.document_state.note_documents_behind_switch(root, lost);
    app.document_state.note_sheet_files_changed();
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
