//! What the documents held in memory mean for the files at their paths, as
//! core operations of [`DocumentState`]: which of them hold work their file
//! does not, which are due a recovery copy, which own a path, and what goes
//! when a file cannot be read back. The recovery copy of a library row is
//! judged in `recovery_landing.rs`.

use std::path::{Path, PathBuf};

use super::{DocumentState, ProjectId};
use crate::app::core::project::paths::path_is_under;

impl DocumentState {
    /// Does the engine held for the sheet at `path`, with or without a tab,
    /// hold edits its file does not? It then wins over the file.
    pub(crate) fn holds_unsaved_sheet(&self, path: &Path) -> bool {
        self.engines.contains_key(path) && self.is_document_dirty(path)
    }

    /// Does the board held at `path` hold edits that are not on disk? A save
    /// clears the flags when it lands, so a write in flight still counts.
    pub(crate) fn is_board_unsaved(&self, path: &Path) -> bool {
        self.holds_pcb(path) && self.is_dirty_or_saving(path)
    }

    /// The held boards a recovery copy is due for.
    pub(crate) fn unsaved_board_paths(&self) -> Vec<PathBuf> {
        let mut paths = self.held_pcb_paths();
        paths.retain(|path| self.is_board_unsaved(path));
        paths
    }

    /// Does the project loaded from `path` hold edits that are not on disk?
    /// A write in flight still counts, as for a board.
    pub(crate) fn is_project_unsaved(&self, path: &Path) -> bool {
        self.is_project_loaded(path) && self.is_dirty_or_saving(path)
    }

    /// The loaded projects a recovery copy is due for. Not a read-only one
    /// (newer minor): it cannot be encoded, and its banner already says so;
    /// autosave stays quiet (#2904).
    pub(crate) fn projects_due_a_copy(&self) -> Vec<PathBuf> {
        (self.projects.iter())
            .filter(|project| self.is_project_unsaved(&project.path))
            .filter(|project| !project.data.is_from_newer_minor())
            .map(|project| project.path.clone())
            .collect()
    }

    /// Does the symbol or footprint draft at `path` hold edits that are not
    /// on disk? A save clears the draft's own flag when it starts, not when
    /// it lands, so a write in flight counts: if it fails the draft is dirty
    /// again and its recovery copy must still be there.
    pub(crate) fn is_primitive_unsaved(&self, path: &Path) -> bool {
        let symbol = self.symbol_editors.get(path).map(|held| held.is_dirty());
        let draft = symbol.or_else(|| (self.footprint_editors.get(path)).map(|f| f.is_dirty()));
        draft.is_some_and(|is_dirty| is_dirty || self.document_saves.is_saving(path))
    }

    fn is_dirty_or_saving(&self, path: &Path) -> bool {
        self.is_document_dirty(path) || self.document_saves.is_saving(path)
    }

    /// Whether a document already owns `path`: it has a tab, a board parked
    /// when its dirty tab closed, or an engine holding unsaved edits (a
    /// parked tab-less engine). A clean tab-less engine owns nothing:
    /// reopening reads the file, which is the truth. Exact path equality,
    /// pending the `CaseFold` key (#1034).
    pub(crate) fn is_path_owned(&self, path: &Path) -> bool {
        self.tabs.iter().any(|tab| tab.path == path)
            || self.holds_pcb(path)
            || self.holds_unsaved_sheet(path)
    }

    /// A document the move of project `id`'s folder from `old_dir` to
    /// `new_dir` would replace: one with a tab or unsaved edits that already
    /// lies under `new_dir`. There is one only when that folder is gone from
    /// the disk. The project's own documents do not count: when only the
    /// letter case changes, they lie under both names. `is_held` says whether
    /// a kind holds a path. The first by path, so a refusal names the same
    /// one each time.
    pub(crate) fn document_held_at_new_folder(
        &self,
        id: ProjectId,
        old_dir: &Path,
        new_dir: &Path,
        is_held: impl Fn(&Path) -> bool,
    ) -> Option<PathBuf> {
        let fold = self.project_by_id(id)?.case_fold;
        let tabs = self.tabs.iter().map(|tab| tab.path.clone());
        tabs.chain(self.dirty_document_paths())
            .filter(|path| {
                path_is_under(path, new_dir, fold) && !path_is_under(path, old_dir, fold)
            })
            .filter(|path| is_held(path))
            .min()
    }

    /// The file of the sheet at `path` cannot be read back. The engine still
    /// holds the sheet of before and is what Ctrl+S writes, so it goes: a
    /// save then has no schematic to write.
    pub(crate) fn drop_unread_sheet(&mut self, path: &Path) {
        self.remove_engine(path);
        self.mark_document_clean(path);
    }

    /// The same for the board of the tab at `tab`: a save then refuses.
    pub(crate) fn drop_unread_board(&mut self, tab: usize, path: &Path) {
        self.drop_pcb_board(tab);
        self.mark_document_clean(path);
    }

    /// The same for a symbol or a footprint, whose draft goes. So does one
    /// whose tab closed for good: a mark with no editor behind it would make
    /// quit's Save All fail on a file nobody can save.
    pub(crate) fn drop_primitive_draft(&mut self, path: &Path) {
        self.footprint_editors.remove(path);
        self.symbol_editors.remove(path);
        self.mark_document_clean(path);
    }
}

#[cfg(test)]
#[path = "held_documents_tests.rs"]
mod tests;
