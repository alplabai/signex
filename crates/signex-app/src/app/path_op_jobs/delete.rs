//! The blocking half of a delete.

use std::path::{Path, PathBuf};

use signex_types::project::SavedProjectFile;

use super::{is_inside_project_root, same_path};
use crate::app::path_ops::DeleteIo;
use crate::app::project_entry_disk::{EntryPatch, remove_entry};
use crate::io_ports::LocalSavedProject;
use crate::persist::SaveBarrier;

/// What `DeleteJob` took off disk.
enum Removed {
    /// A file, or a `.snxlib` directory package, whole.
    Plain,
    /// A library manifest file and, when `cleaned`, its known folders.
    Library {
        cleaned: Option<PathBuf>,
        left: Vec<PathBuf>,
    },
}

/// Deletes a file or `.snxlib` directory, but only when it is provably inside
/// the owning project's folder and not a shared library (#139). Delete moves
/// to the OS bin; a bin that refuses leaves everything in place (#2652).
pub struct DeleteJob {
    /// Where the deleted files go: never a permanent removal.
    pub bin: crate::io_ports::RecycleBin,
    pub target: PathBuf,
    pub project_root: Option<PathBuf>,
    /// Resolved paths of the project's Shared and Global libraries.
    pub shared_libraries: Vec<PathBuf>,
    pub saves: SaveBarrier,
    /// The owning project's saved `.snxprj` and case rules: its entry for the
    /// target is removed in the same job, so the saved project never names a
    /// file that is gone (#1849).
    pub project: Option<(PathBuf, crate::app::state::scope::CaseFold)>,
}

impl DeleteJob {
    pub fn run(self) -> (DeleteIo, EntryPatch) {
        match self.target.try_exists() {
            Ok(true) => {}
            // Nothing to delete, but the saved project still lists the row.
            Ok(false) => {
                return (
                    DeleteIo::Orphan,
                    self.drop_entry().unwrap_or_else(unwritten),
                );
            }
            Err(e) => return (DeleteIo::CheckFailed(e.to_string()), EntryPatch::NotListed),
        }
        if !self.is_deletable() {
            return (DeleteIo::Refused, EntryPatch::NotListed);
        }
        // A write still running for this file would recreate it after the
        // delete; let it finish first.
        self.saves.wait();
        self.delete_and_drop_entry()
    }

    /// Remove the project's entry first, then the file: a project that cannot
    /// be written deletes nothing, and a file that cannot be deleted gets its
    /// entry back, so disk never holds a project naming a deleted file nor an
    /// orphaned file the project forgot.
    pub(super) fn delete_and_drop_entry(&self) -> (DeleteIo, EntryPatch) {
        let original = self
            .project
            .as_ref()
            .and_then(|(file, _)| std::fs::read(file).ok());
        let entry = match self.drop_entry() {
            Ok(entry) => entry,
            Err(e) => {
                let why =
                    format!("the project file could not be written ({e}); nothing was deleted");
                return (DeleteIo::Failed(why), EntryPatch::NotListed);
            }
        };
        let refusal = match self.remove_target() {
            Ok(Removed::Plain) => return (DeleteIo::Deleted, entry),
            Ok(Removed::Library { cleaned, left }) => {
                return (DeleteIo::DeletedLibrary { cleaned, left }, entry);
            }
            Err(refusal) => refusal,
        };
        let EntryPatch::Patched(..) = &entry else {
            return (DeleteIo::NotBinned(refusal), EntryPatch::NotListed);
        };
        let Some((file, _)) = &self.project else {
            return (DeleteIo::NotBinned(refusal), EntryPatch::NotListed);
        };
        // The entry is gone from the saved project: put the original bytes
        // back, and when that is impossible say the project is stale. Through
        // the port, so a linked project file stays a link (#3960).
        let saved: &dyn SavedProjectFile = &LocalSavedProject::default();
        let restored = match &original {
            Some(original) => saved
                .write_bytes(file, original)
                .map_err(|back| back.to_string()),
            None => Err("the original could not be read".to_string()),
        };
        match restored {
            Ok(()) => (DeleteIo::NotBinned(refusal), EntryPatch::NotListed),
            Err(back) => (
                DeleteIo::FailedProjectStale(format!(
                    "it could not be moved to the bin ({refusal}), so nothing was deleted; the \
                     project file {} no longer lists it and could not be restored ({back}). Save \
                     the project to list it again",
                    file.display()
                )),
                EntryPatch::NotListed,
            ),
        }
    }

    /// Move the target to the bin. A `.snxlib` directory package is itself
    /// the library and goes whole; a `.snxlib` file goes by its known
    /// artifacts only (see `library_delete`). A refusal moved nothing.
    fn remove_target(&self) -> Result<Removed, crate::io_ports::BinRefusal> {
        if is_library_manifest(&self.target) && self.target.is_file() {
            return self.delete_library();
        }
        self.bin.move_to_bin(&self.target).map(|()| Removed::Plain)
    }

    /// A manifest directly in the project folder, or in a folder another
    /// library or a project document shares, gets no folder clean-up.
    fn delete_library(&self) -> Result<Removed, crate::io_ports::BinRefusal> {
        let library_dir = self.target.parent().filter(|dir| {
            self.project_root
                .as_deref()
                .is_some_and(|root| is_inside_project_root(dir, root))
                && !crate::app::library_delete::holds_other_library(dir, &self.target)
                && !crate::app::library_delete::holds_project_files(dir)
        });
        let left =
            crate::app::library_delete::delete_library(&self.target, library_dir, &self.bin)?;
        Ok(Removed::Library {
            cleaned: library_dir.map(Path::to_path_buf),
            left,
        })
    }

    fn drop_entry(&self) -> Result<EntryPatch, signex_types::project::ProjectError> {
        match &self.project {
            Some((file, fold)) => remove_entry(file, &self.target, *fold),
            None => Ok(EntryPatch::NotListed),
        }
    }

    fn is_deletable(&self) -> bool {
        let contained = self
            .project_root
            .as_deref()
            .is_some_and(|root| is_inside_project_root(&self.target, root));
        contained
            && !self
                .shared_libraries
                .iter()
                .any(|library| same_path(library, &self.target))
    }
}

fn is_library_manifest(target: &Path) -> bool {
    crate::app::file_extension::has_extension(target, "snxlib")
}

/// An orphan row whose project entry could not be dropped on disk: the
/// in-memory removal then waits for a save, as before.
fn unwritten(error: signex_types::project::ProjectError) -> EntryPatch {
    EntryPatch::Unreadable(error.to_string())
}
