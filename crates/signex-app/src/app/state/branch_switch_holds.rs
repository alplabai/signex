//! What holds a History branch switch back or keeps its old content from
//! being saved (#3076), as core operations of [`DocumentState`]: the Save All
//! probes still running and the projects behind their file. The app side,
//! which decides when, is `crate::app::project_git::switch`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::reads::lies_under;
use super::{DocumentState, LoadedProject, ProjectId};
use crate::app::TabKind;
use crate::app::core::project::paths::project_pages;

impl DocumentState {
    /// A switch of the repository at `root` starts: its files are not to be
    /// written until it ends.
    pub(crate) fn begin_branch_switch(&mut self, root: PathBuf) {
        self.branch_switch = Some(root);
        self.disk_poll.note_branch_switch();
    }

    /// A switch rewrote the files `changed`, relative to `root`: every open
    /// sheet and board among them, edited or not, holds the earlier branch
    /// until it is read again, saved or closed. Noted when the switch lands,
    /// so a document opened after it is not among them. Compared by identity,
    /// so one open under another spelling is noted too.
    pub(crate) fn note_documents_behind_switch(&mut self, root: &Path, changed: &[PathBuf]) {
        let changed: HashSet<String> = (changed.iter())
            .map(|rel| self.document_path_key(&root.join(rel)))
            .collect();
        let behind: Vec<PathBuf> = (self.tabs.iter())
            .filter(|tab| matches!(tab.kind, TabKind::Schematic | TabKind::Pcb))
            .map(|tab| &tab.path)
            .chain(self.engines.keys())
            .filter(|path| changed.contains(&self.document_path_key(path)))
            .cloned()
            .collect();
        for path in behind {
            self.document_saves.note_behind_switch(path);
        }
    }

    /// The open projects that may read a file of the repository at `root`:
    /// their folder is in it or holds it, or one of their pages is in it.
    pub(crate) fn projects_reading_under(&self, root: &Path) -> Vec<ProjectId> {
        let reads_it = |project: &&LoadedProject| {
            lies_under(root, project.dir())
                || lies_under(project.dir(), root)
                || (project_pages(Some(project)).iter()).any(|page| lies_under(root, page))
        };
        (self.projects.iter().filter(reads_it))
            .map(|project| project.id)
            .collect()
    }

    /// A Save All pass started probing its volumes: a switch waits for it.
    pub(crate) fn begin_save_all_probe(&mut self) {
        self.save_all_probes += 1;
    }

    /// A Save All pass's probes landed.
    pub(crate) fn finish_save_all_probe(&mut self) {
        self.save_all_probes = self.save_all_probes.saturating_sub(1);
    }

    /// The projects `ids` hold content older than their file: a save of
    /// them is refused until they are read again.
    pub(crate) fn mark_projects_behind_disk(&mut self, ids: impl IntoIterator<Item = ProjectId>) {
        self.projects_behind_disk.extend(ids);
    }

    /// Project `id` closed: it is read again from its file next time.
    pub(crate) fn forget_project_behind_disk(&mut self, id: ProjectId) {
        self.projects_behind_disk.remove(&id);
    }
}
