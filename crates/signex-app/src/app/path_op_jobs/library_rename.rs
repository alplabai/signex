//! The blocking half of a library rename and of its rollback.

use std::path::PathBuf;

use signex_types::project::{LibraryRetarget, SavedProjectFile, retarget_library_entry_with};

use super::move_file::{move_back, move_file};
use crate::app::path_ops::{LibraryRenameIo, RenameIoError};
use crate::persist::SaveBarrier;

/// Moves a `.snxlib` and re-points its saved `.snxprj` entry, undoing the
/// move when the project file cannot follow.
pub struct LibraryRenameJob {
    pub old: PathBuf,
    pub new: PathBuf,
    pub project_path: PathBuf,
    pub saves: SaveBarrier,
}

impl LibraryRenameJob {
    /// Runs the job; the project file is read and written through `saved`,
    /// so a linked one stays a link (#3829).
    pub fn run(self, saved: &dyn SavedProjectFile) -> LibraryRenameIo {
        self.saves.wait();
        match move_file(&self.old, &self.new) {
            Err(RenameIoError::TargetExists) => return LibraryRenameIo::TargetExists,
            Err(RenameIoError::Os(e)) => return LibraryRenameIo::NotRenamed(e),
            Err(RenameIoError::ProjectNotPatched { reason, .. }) => {
                return LibraryRenameIo::NotRenamed(reason);
            }
            Ok(()) => {}
        }
        let new_name = self.new.file_name().unwrap_or_default();
        match retarget_library_entry_with(saved, &self.project_path, &self.old, new_name) {
            Ok(outcome) => LibraryRenameIo::Moved(outcome),
            Err(e) => LibraryRenameIo::ProjectNotPatched {
                reason: format!("the project file could not be written ({e})"),
                moved_back: move_back(&self.new, &self.old),
            },
        }
    }
}

/// Undoes a library rename the app could not follow: points the saved
/// `.snxprj` back at the old name (when it was patched), then moves the
/// library back.
pub struct LibraryRollbackJob {
    pub old: PathBuf,
    pub new: PathBuf,
    pub project_path: PathBuf,
    pub patched: bool,
}

impl LibraryRollbackJob {
    /// Runs the job; the project file is read and written through `saved`.
    pub fn run(self, saved: &dyn SavedProjectFile) -> (Result<(), String>, Result<(), String>) {
        let patch_undo = if self.patched {
            self.undo_patch(saved)
        } else {
            Ok(())
        };
        let moved_back = move_back(&self.new, &self.old);
        (patch_undo, moved_back)
    }

    fn undo_patch(&self, saved: &dyn SavedProjectFile) -> Result<(), String> {
        let old_name = self.old.file_name().unwrap_or_default();
        let outcome: Result<LibraryRetarget, _> =
            retarget_library_entry_with(saved, &self.project_path, &self.new, old_name);
        outcome.map(|_| ()).map_err(|back| {
            format!(
                "; the project file {} still lists {}: {back}. Save the project to fix it",
                self.project_path.display(),
                self.new.display()
            )
        })
    }
}
