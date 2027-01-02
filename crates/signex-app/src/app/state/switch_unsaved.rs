//! What holds a History branch switch back, as core operations of
//! [`DocumentState`] (ADR-0006): the unsaved documents it puts at risk, the
//! work still running, and what keeps a project open on its old file once
//! the files moved. The app side is `crate::app::project_git`.

use std::path::{Path, PathBuf};

use super::DocumentState;
use super::sheet_refs::CloseScan;

/// Why a branch switch cannot start now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SwitchHold {
    /// The first document with unsaved edits. It comes before
    /// [`Self::WorkRunning`]: it is what the person can act on.
    Unsaved(PathBuf),
    /// A save, restore, commit, folder move or another write still runs.
    WorkRunning,
}

impl DocumentState {
    /// Why a switch of the repository at `root` cannot start now;
    /// `a_write_is_running` is [`Self::a_write_is_running`]'s answer.
    pub(crate) fn switch_hold(&self, root: &Path, a_write_is_running: bool) -> Option<SwitchHold> {
        if let Some(path) = self.unsaved_for_switch(root).into_iter().next() {
            return Some(SwitchHold::Unsaved(path));
        }
        let commits = &self.version_queue;
        let committing = (commits.files())
            .any(|file| file.root.starts_with(root) || root.starts_with(&file.root));
        let mut projects = (self.projects.iter()).filter(|p| p.dir().starts_with(root));
        let project_busy = projects.any(|project| {
            commits.has_deferred(project.id)
                || self.project_folder_renames.contains(&project.id)
                || (commits.files()).any(|file| file.root == Path::new(&project.data.dir))
        });
        let busy = committing
            || project_busy
            || self.document_saves.is_any_saving()
            || !self.pending_restores.is_empty()
            || self.branch_switch.is_some()
            || a_write_is_running;
        busy.then_some(SwitchHold::WorkRunning)
    }

    /// Whether a job that writes files still runs anywhere, `elsewhere`
    /// saying so of the libraries and the font copies. Saves, History
    /// restores and commits are not among them: [`Self::switch_hold`] asks
    /// for those itself.
    pub(crate) fn a_write_is_running(&self, elsewhere: bool) -> bool {
        !self.pending_path_ops.is_empty()
            || !self.project_writes.is_empty()
            || !self.new_project_writes.is_empty()
            || !self.block_diagrams.saving.is_empty()
            || (self.notebooks.values()).any(|notebook| notebook.saving)
            || self.altium_import_running.is_some()
            || self.save_all_probes > 0
            || self.agent_edits.in_flight > 0
            || self.autosave.is_restoring()
            || elsewhere
    }

    /// The unsaved files a switch of `root` puts at risk, sorted: those in
    /// the repository, and those a project in it reaches from outside (a
    /// `../` child sheet), which its reopen would close. A board's unapplied
    /// sketch and a Component row are not files and are not among them.
    pub(crate) fn unsaved_for_switch(&self, root: &Path) -> Vec<PathBuf> {
        // Under the identity rule, so another spelling of the repository's
        // folder still finds the document (#3743).
        let root_key = self.document_path_key(root);
        let in_root = |path: &Path| {
            Path::new(&self.document_path_key(path)).starts_with(Path::new(&root_key))
        };
        let (mut paths, outside): (Vec<PathBuf>, Vec<PathBuf>) =
            (self.unsaved_files().into_iter()).partition(|path| in_root(path));
        if !outside.is_empty() {
            for (index, project) in self.projects.iter().enumerate() {
                if !in_root(project.dir()) {
                    continue;
                }
                let reach = self.lexical_reach_sets(project.case_fold);
                let reached = outside.iter().filter(|path| reach.reached_by(index, path));
                paths.extend(reached.cloned());
            }
        }
        paths.sort();
        paths.dedup();
        paths
    }

    /// The file that keeps the project of `project_file` open on its old
    /// content after a switch changed that file; `None` lets it reopen. First
    /// the project file, when an extension held it since the switch started
    /// (`is_leased`, #3076) or it is unsaved, then what only this project
    /// holds unsaved (`scan`), as the Close Project prompt would: closing
    /// without asking would drop those edits. What `scan` keeps open anyway
    /// holds nothing.
    pub(crate) fn holds_reopen(
        &self,
        project_file: &Path,
        is_leased: bool,
        scan: &CloseScan,
    ) -> Option<PathBuf> {
        if is_leased || self.is_document_dirty(project_file) {
            return Some(project_file.to_path_buf());
        }
        (scan.mine.first().cloned())
            .or_else(|| scan.mine_rows.first().map(|row| row.library_path.clone()))
    }
}

#[cfg(test)]
#[path = "switch_unsaved_tests.rs"]
mod tests;
