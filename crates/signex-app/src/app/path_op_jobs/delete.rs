//! The blocking half of a delete: check the target, plan what goes to the
//! bin, and hand the store one `RemoveEntry` (write-ledger.md, E2). The store
//! drops the project's entry first, and puts it back when the bin refuses the
//! target, so the saved project never names a file that is gone (#1849).

use std::path::{Path, PathBuf};
use std::time::Instant;

use signex_io::{
    DiskState, EndReason, Failure, Listed, NotDone, OperationOutcome, RemoveEntry, Rewrite,
    StoreKey, ToBin,
};

use super::retarget::{said, warn_unflushed};
use super::{is_inside_project_root, same_path};
use crate::app::handlers::document_files::store_create::{StoreFiles, key_of};
use crate::app::handlers::document_files::store_path_op::DeleteFiles;
use crate::app::handlers::document_files::version_of;
use crate::app::library_delete::{self, LibraryRemoval};
use crate::app::path_ops::DeleteIo;
use crate::app::project_entry_disk::{EntryPatch, patch_entry, remove_entries};
use crate::app::state::scope::CaseFold;
use crate::io_ports::BinRefusal;
use crate::persist::ContentHash;

/// What the delete takes off disk.
enum Target {
    /// Nothing is there: only the project's entry goes.
    Orphan,
    /// A file, or a `.snxlib` directory package, whole.
    Plain,
    /// A library manifest with what belongs to it.
    Library(LibraryRemoval),
}

/// Deletes a file or `.snxlib` directory, but only when it is provably inside
/// the owning project's folder and not a shared library (#139). Delete moves
/// to the OS bin; a bin that refuses leaves everything in place (#2652).
pub(crate) struct DeleteJob {
    pub target: PathBuf,
    /// `target` is a `.snxlib` folder.
    pub is_package: bool,
    /// The project's files, and the delete's own grant.
    pub files: DeleteFiles,
    /// Resolved paths of the project's Shared and Global libraries.
    pub shared_libraries: Vec<PathBuf>,
    pub project_file: PathBuf,
    pub fold: CaseFold,
    /// What the project file held when it was read or last saved: one that
    /// holds something else stops the delete.
    pub known: Option<ContentHash>,
    pub deadline: Instant,
}

impl DeleteJob {
    pub(crate) fn run(self) -> (DeleteIo, EntryPatch) {
        let ended =
            |done: Result<_, DeleteIo>| done.unwrap_or_else(|io| (io, EntryPatch::NotListed));
        match self.target.try_exists() {
            Ok(true) => {}
            // Nothing to delete, but the saved project still lists the row.
            Ok(false) => return ended(self.delete(Target::Orphan, Vec::new())),
            Err(e) => return ended(Err(DeleteIo::CheckFailed(e.to_string()))),
        }
        if !self.is_deletable() {
            return ended(Err(DeleteIo::Refused));
        }
        ended(
            self.planned()
                .and_then(|(target, to_bin)| self.delete(target, to_bin)),
        )
    }

    /// Hand the store the removal of `to_bin`, which is `target` and what
    /// goes with it.
    fn delete(
        &self,
        target: Target,
        to_bin: Vec<ToBin>,
    ) -> Result<(DeleteIo, EntryPatch), DeleteIo> {
        let entry = match self.entry_dropped() {
            Ok(entry) => entry,
            // The in-memory removal then waits for a save.
            Err(why) if matches!(target, Target::Orphan) => EntryPatch::Unreadable(why),
            Err(why) => return Err(not_written(&why)),
        };
        let plan = RemoveEntry {
            entry: self.rewrite(&entry)?,
            to_bin,
            folders: folder_keys(&target)?,
            deadline: self.deadline,
        };
        if plan.keys().is_empty() {
            return Ok((DeleteIo::Orphan, entry));
        }
        let first = plan.to_bin.first().map(|removal| removal.key().clone());
        let outcome = self.files.remove(plan).map_err(DeleteIo::Failed)?;
        warn_unflushed(&outcome);
        match (target, first) {
            (Target::Orphan, _) | (_, None) => Ok(orphan(&outcome, entry)),
            (target, Some(first)) => {
                if !matches!(outcome.state(&first), DiskState::Applied(_)) {
                    return Err(self.not_deleted(&outcome, &first));
                }
                Ok((self.deleted(target, &outcome), entry))
            }
        }
    }

    /// The target and everything that goes with it, the target first.
    fn planned(&self) -> Result<(Target, Vec<ToBin>), DeleteIo> {
        let files = &self.files.files;
        if self.is_package {
            let whole = ToBin::WholeFolder(key_of(&self.target).map_err(DeleteIo::Failed)?);
            return Ok((Target::Plain, vec![whole]));
        }
        let file = document(files, &self.target).map_err(|why| {
            DeleteIo::Failed(format!("it could not be read ({why}); nothing was deleted"))
        })?;
        if !crate::app::file_extension::has_extension(&self.target, "snxlib") {
            return Ok((Target::Plain, vec![file]));
        }
        let list = |folder: &Path| listed(files, folder);
        let library = library_delete::plan(&self.target, self.project_dir(), self.fold, &list);
        // One that cannot be read is not planned: it stays and is reported.
        let known = (library.files.iter()).filter_map(|path| document(files, path).ok());
        let to_bin = std::iter::once(file).chain(known).collect();
        Ok((Target::Library(library), to_bin))
    }

    fn project_dir(&self) -> &Path {
        self.project_file.parent().unwrap_or(Path::new(""))
    }

    /// The project file without its entry for the target, not written.
    fn entry_dropped(&self) -> Result<EntryPatch, String> {
        let files = &self.files.files;
        let bytes = match files.read(&self.project_file) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(EntryPatch::NoProjectFile),
            Err(why) => return Ok(EntryPatch::Unreadable(why)),
        };
        let is_there = |name: &str| {
            let file = files.read(&self.project_dir().join(name));
            file.is_ok_and(|file| file.is_some())
        };
        let patch = patch_entry(&self.project_file, &bytes, is_there, |data, dir| {
            remove_entries(data, dir, &self.target, self.fold)
        })
        .map_err(|error| error.to_string())?;
        match &patch {
            EntryPatch::Patched(_, read) if self.known.is_some_and(|known| known != *read) => {
                Err("another program changed it".into())
            }
            _ => Ok(patch),
        }
    }

    fn rewrite(&self, entry: &EntryPatch) -> Result<Option<Rewrite>, DeleteIo> {
        let EntryPatch::Patched(bytes, read) = entry else {
            return Ok(None);
        };
        Ok(Some(Rewrite {
            key: key_of(&self.project_file).map_err(DeleteIo::Failed)?,
            version: version_of(*read),
            bytes: bytes.to_vec(),
        }))
    }

    /// Why the target, `first` of the plan, is still there, and what became
    /// of the project's entry.
    fn not_deleted(&self, outcome: &OperationOutcome, first: &StoreKey) -> DeleteIo {
        let (stopped, why) = match &outcome.ended {
            EndReason::Stopped { key, why } => (key, why),
            EndReason::Unsupported => return DeleteIo::NotBinned(BinRefusal::NoBin),
            EndReason::Done => return DeleteIo::Failed("the store did not remove it".into()),
        };
        let project = key_of(&self.project_file).ok();
        if project.as_ref() == Some(stopped) {
            if *outcome.state(stopped) != DiskState::Unknown {
                return not_written(&said(why));
            }
            return DeleteIo::FailedProjectStale(format!(
                "nothing was deleted; the project file {} could not be read back after it was \
                 written ({}) and may no longer list it. Save the project to list it again",
                self.project_file.display(),
                said(why)
            ));
        }
        let not_back = (outcome.kept.iter()).find(|(key, _)| Some(key) == project.as_ref());
        if let Some((_, back)) = not_back {
            return DeleteIo::FailedProjectStale(format!(
                "it could not be moved to the bin ({}), so nothing was deleted; the project file \
                 {} no longer lists it and could not be restored ({}). Save the project to list \
                 it again",
                said(why),
                self.project_file.display(),
                said(back)
            ));
        }
        match why {
            NotDone::Failed(Failure::NoBin) => DeleteIo::NotBinned(BinRefusal::NoBin),
            NotDone::Failed(Failure::Io(reason)) => {
                DeleteIo::NotBinned(BinRefusal::Failed(reason.clone()))
            }
            _ if stopped == first => {
                DeleteIo::Failed(format!("{}; nothing was deleted", said(why)))
            }
            _ => DeleteIo::Failed(format!("{stopped}: {}; nothing was deleted", said(why))),
        }
    }

    fn is_deletable(&self) -> bool {
        let contained = self
            .project_file
            .parent()
            .is_some_and(|root| is_inside_project_root(&self.target, root));
        contained
            && !self
                .shared_libraries
                .iter()
                .any(|library| same_path(library, &self.target))
    }

    /// The target is in the bin; what of a library is still there is listed.
    fn deleted(&self, target: Target, outcome: &OperationOutcome) -> DeleteIo {
        let Target::Library(library) = target else {
            return DeleteIo::Deleted;
        };
        let kept: Vec<_> = (outcome.kept.iter())
            .map(|(key, why)| (key.clone(), said(why)))
            .collect();
        let why_kept = |path: &Path| {
            let key = key_of(path).ok()?;
            let (_, why) = kept.iter().find(|(kept, _)| *kept == key)?;
            Some(why.clone())
        };
        let list = |folder: &Path| listed(&self.files.files, folder);
        let left = library.left(&list, why_kept);
        DeleteIo::DeletedLibrary {
            cleaned: library.dir,
            left,
        }
    }
}

/// What `folder` holds; `None`, told in Messages, when it cannot be listed.
fn listed(files: &StoreFiles, folder: &Path) -> Option<Vec<Listed>> {
    let entries = files.list(folder).inspect_err(|why| {
        let folder = folder.display();
        crate::diagnostics::log_warning(format!("{folder} could not be listed: {why}"));
    });
    entries.ok()
}

/// The removal of the file at `path` as it is now.
fn document(files: &StoreFiles, path: &Path) -> Result<ToBin, String> {
    let bytes = files.read(path)?.ok_or("it is not there any more")?;
    Ok(ToBin::Document {
        key: key_of(path)?,
        version: version_of(ContentHash::of(&bytes)),
    })
}

fn folder_keys(target: &Target) -> Result<Vec<StoreKey>, DeleteIo> {
    let Target::Library(library) = target else {
        return Ok(Vec::new());
    };
    let keys = library.folders.iter().map(|folder| key_of(folder));
    keys.collect::<Result<_, _>>().map_err(DeleteIo::Failed)
}

fn not_written(why: &str) -> DeleteIo {
    DeleteIo::Failed(format!(
        "the project file could not be written ({why}); nothing was deleted"
    ))
}

/// The end of a delete whose target was gone already: an entry that was not
/// dropped on disk leaves the in-memory removal waiting for a save.
fn orphan(outcome: &OperationOutcome, entry: EntryPatch) -> (DeleteIo, EntryPatch) {
    match &outcome.ended {
        EndReason::Stopped { why, .. } => (DeleteIo::Orphan, EntryPatch::Unreadable(said(why))),
        _ => (DeleteIo::Orphan, entry),
    }
}
