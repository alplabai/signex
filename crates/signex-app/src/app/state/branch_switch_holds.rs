//! What holds a History branch switch back or keeps its old content from
//! being saved (#3076), as core operations of [`DocumentState`]: the Save All
//! probes still running and the projects behind their file. The app side,
//! which decides when, is `crate::app::project_git::switch`.

use super::{DocumentState, ProjectId};

impl DocumentState {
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
