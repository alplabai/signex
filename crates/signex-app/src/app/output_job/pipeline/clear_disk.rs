//! What Clear the folder asks of the disk (#3275). Clear deletes, and no
//! catalog row holds `delete` yet, so it runs on the direct file system for
//! every run, a person's too: [`LocalDisk`] is its one implementation, and
//! the disk a package is written through ([`super::disk::PackageDisk`], the
//! `ArtifactSink`) never deletes. Rules: docs/OUTPUT_JOBS.md, "Package".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};
use signex_types::output_job::{is_kept, is_owned_folder};

use super::Layout;
use super::disk::{LocalDisk, io_failed, read_failed, real_below};
use super::written::WrittenList;
use crate::app::output_job::write::resolved;

/// The files Clear's find named, each with the identity of the file it
/// saw there: its inode on Unix, read with the listing at no extra IO, and
/// `None` where the listing gives none (Windows).
pub(super) type Seen = BTreeMap<String, Option<u64>>;

/// What a walk of Clear does with each file it finds.
#[derive(Debug)]
pub(super) enum ClearStep<'a> {
    /// Name it only, so the list can drop it before anything is deleted,
    /// and keep what was seen there.
    Find(&'a mut Seen),
    /// Delete it, only when find saw it and it is still the file find saw:
    /// a name equal to one find saw is not proof the file is the job's.
    Delete(&'a Seen),
}

/// The identity of the file `entry` names, as the listing gives it.
#[cfg(unix)]
fn file_id(entry: &std::fs::DirEntry) -> Option<u64> {
    use std::os::unix::fs::DirEntryExt as _;
    Some(entry.ino())
}

/// The identity of the file `entry` names: Windows lists none.
#[cfg(not(unix))]
fn file_id(_entry: &std::fs::DirEntry) -> Option<u64> {
    None
}

/// Clear's checks and its walk.
pub(super) trait ClearDisk {
    /// The real place of `folder`, links followed; `Err` when Clear must not
    /// run there: the folder is the project folder or the job file's own
    /// folder, lies in a dot folder or a folder of the project's own content
    /// (`PROJECT_OWNED`), or holds a repository or a project file. Checked
    /// before anything is written.
    fn clear_allowed(&self, folder: &Path, layout: &Layout) -> Result<PathBuf, Translatable>;

    /// The files in `folder` and its subfolders, one level deep, that are
    /// not in `written` (this run's files) and that an earlier run of the job
    /// wrote (`list`): a file the job never wrote is never deleted. Folders,
    /// links, dot names and Signex documents are left as they are. Each file
    /// is deleted at [`ClearStep::Delete`] only, and its name added to
    /// `found` as it goes, so a stop part-way still names what was deleted.
    fn walk(
        &self,
        step: ClearStep<'_>,
        folder: &Path,
        written: &BTreeSet<String>,
        list: &WrittenList,
        found: &mut Vec<String>,
    ) -> Result<(), Translatable>;
}

impl ClearDisk for LocalDisk {
    fn clear_allowed(&self, folder: &Path, layout: &Layout) -> Result<PathBuf, Translatable> {
        let refused = |why: MessageId| -> Result<PathBuf, Translatable> {
            Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_CLEAR_REFUSED)
                .arg("folder", folder.display().to_string())
                .arg("why", Translatable::new(why)))
        };
        let (Some(at), Some(below)) = (resolved(folder), real_below(folder, &layout.project_dir))
        else {
            return refused(ids::OUTPUT_JOB_PACKAGE_CLEAR_OUTSIDE);
        };
        if below.as_os_str().is_empty() {
            return refused(ids::OUTPUT_JOB_PACKAGE_CLEAR_PROJECT_FOLDER);
        }
        if std::fs::canonicalize(&layout.job_dir).is_ok_and(|dir| dir == at) {
            return refused(ids::OUTPUT_JOB_PACKAGE_CLEAR_JOB_FOLDER);
        }
        for part in below.components() {
            let Component::Normal(name) = part else {
                return refused(ids::OUTPUT_JOB_PACKAGE_CLEAR_NOT_BELOW);
            };
            if is_owned_folder(&name.to_string_lossy()) {
                return refused(ids::OUTPUT_JOB_PACKAGE_CLEAR_OWNED);
            }
        }
        let Ok(entries) = std::fs::read_dir(&at) else {
            return Ok(at);
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_project = Path::new(&name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("snxprj"));
            if name.eq_ignore_ascii_case(".git") || is_project {
                return refused(ids::OUTPUT_JOB_PACKAGE_CLEAR_REPOSITORY);
            }
        }
        Ok(at)
    }

    fn walk(
        &self,
        mut step: ClearStep<'_>,
        folder: &Path,
        written: &BTreeSet<String>,
        list: &WrittenList,
        found: &mut Vec<String>,
    ) -> Result<(), Translatable> {
        let listing = |dir: &Path| {
            std::fs::read_dir(dir)
                .map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_LIST_FAILED, dir, &e))
        };
        let mut dirs: Vec<(PathBuf, String)> = vec![(folder.to_path_buf(), String::new())];
        let mut depth = 0;
        while let Some((dir, prefix)) = dirs.pop() {
            for entry in listing(&dir)? {
                let entry =
                    entry.map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_LIST_FAILED, &dir, &e))?;
                let kind = entry
                    .file_type()
                    .map_err(|e| read_failed(&entry.path(), &e))?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if is_kept(&name) {
                    continue;
                }
                let shown = format!("{prefix}{name}");
                if kind.is_dir() && depth == 0 {
                    dirs.push((entry.path(), format!("{shown}/")));
                } else if kind.is_file() && !written.contains(&shown) && list.holds(&entry.path()) {
                    if let ClearStep::Delete(seen) = &step {
                        if seen.get(&shown) != Some(&file_id(&entry)) {
                            continue;
                        }
                        std::fs::remove_file(entry.path()).map_err(|e| {
                            io_failed(ids::OUTPUT_JOB_PACKAGE_DELETE_FAILED, &entry.path(), &e)
                        })?;
                    }
                    if let ClearStep::Find(seen) = &mut step {
                        seen.insert(shown.clone(), file_id(&entry));
                    }
                    found.push(shown);
                }
            }
            depth = 1;
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
#[path = "clear_disk_tests.rs"]
mod tests;
