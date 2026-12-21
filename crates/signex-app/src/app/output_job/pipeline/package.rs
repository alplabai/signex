//! Package, the last step of a run (mockup row 114, "Output container"):
//! every file written at once, crash-safely, into the job's folder (a
//! release folder named with the revision and the date, one subfolder per
//! group when asked), the files earlier runs of the job wrote and this one
//! did not cleared when asked (`written.rs`, #3275),
//! and a zip of the run beside the folder. Blocking: run off the UI thread.
//! A job file arrives with a cloned project, so everything it names is
//! untrusted (#3247): every folder a file goes in, and the zip's, stays
//! inside the project folder, links followed, and Clear never touches a
//! folder that holds the project's own content. Rules: docs/OUTPUT_JOBS.md,
//! "Package". Every probe, folder and file goes through a [`PackageDisk`]:
//! the `ArtifactSink` for a person's run, the direct file system for the
//! rest (`disk.rs`); Clear and the written-files list use the direct file
//! system on both.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_i18n::{Translatable, ids};
// The name rules (plain names, kept names, owned folders, the release
// suffixes) are shared code in `signex_types::output_job::placement`; the
// disk checks that use them stay here.
use signex_types::output_job::{
    MAX_SAME_DAY, PlaceRefusal, PlacedName, is_kept, is_plain_name, place_name,
};

use super::Layout;
use super::clear_disk::{ClearDisk, ClearStep, Seen};
use super::disk::{PackageDisk, io_failed};
use super::written::WrittenList;
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::output_job::write::WrittenOutput;

/// What Package wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct Packaged {
    /// The folder written, the release folder when there is one.
    pub folder: PathBuf,
    pub outputs: Vec<WrittenOutput>,
    /// The zip beside the folder, by name.
    pub zip: Option<String>,
    /// Files Clear the folder deleted, relative to the folder.
    pub removed: Vec<String>,
    /// The files the Gerber Viewer reads, relative to the folder.
    pub viewable: Vec<String>,
    /// The list of files the job wrote could not be read or kept (#3275).
    pub warnings: Vec<Translatable>,
    /// Why writing stopped after some outputs landed; `outputs` then holds
    /// exactly those. The files of a run are not written atomically.
    pub unfinished: Option<Translatable>,
}

/// One file of the run, placed in the folder.
struct Placed {
    /// Below the folder.
    relative: PathBuf,
    /// `relative`, `/`-separated.
    shown: String,
    file: JobFile,
}

/// The release folder under `base`: `name`, else the first of `name-2`,
/// `name-3`, ... that does not exist, so a second run on the same day never
/// writes into the first one's folder. `name` must be one plain name.
fn release_folder(
    disk: &dyn PackageDisk,
    base: &Path,
    name: &str,
) -> Result<PathBuf, Translatable> {
    if !is_plain_name(name) {
        return Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_RELEASE_NOT_PLAIN)
            .arg("name", format!("{name:?}")));
    }
    disk.first_free(base, name).ok_or_else(|| {
        Translatable::new(ids::OUTPUT_JOB_PACKAGE_RELEASE_FULL)
            .arg("count", MAX_SAME_DAY)
            .arg("name", name.to_string())
    })
}

/// Place every file below the folder; `Err` for a name that is not inside
/// it, for two files on one name (any case), and for a name with a part
/// Clear keeps ([`is_kept`]): a `.git` gitfile or a `.snx*` document would
/// be replaced by an export (#3247).
fn place(layout: &Layout, files: Vec<JobFile>) -> Result<Vec<Placed>, Translatable> {
    let mut placed: Vec<Placed> = Vec::with_capacity(files.len());
    let mut names: BTreeSet<String> = BTreeSet::new();
    for file in files {
        let group = layout
            .groups
            .as_ref()
            .and_then(|groups| groups.get(&file.output))
            .map(|group| group.folder());
        let PlacedName { relative, shown } =
            place_name(&file.file, group).map_err(|refusal| match refusal {
                PlaceRefusal::NotAFileName(file) => {
                    Translatable::new(ids::OUTPUT_JOB_PACKAGE_NOT_A_FILE_NAME).arg("file", file)
                }
                PlaceRefusal::KeptName(shown) => {
                    Translatable::new(ids::OUTPUT_JOB_PACKAGE_KEPT_NAME).arg("file", shown)
                }
            })?;
        if !names.insert(shown.to_lowercase()) {
            return Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_SAME_FILE).arg("file", shown));
        }
        placed.push(Placed {
            relative,
            shown,
            file,
        });
    }
    Ok(placed)
}

/// Write `files` as `layout` lays them out, through `disk`, with Clear on
/// `clear_disk`. Every name and folder is checked, and the zip built, before
/// anything is written.
pub(super) fn write_package(
    disk: &dyn PackageDisk,
    clear_disk: &dyn ClearDisk,
    layout: &Layout,
    files: Vec<JobFile>,
) -> Result<Packaged, Translatable> {
    let project = &layout.project_dir;
    disk.confined(&layout.folder, project)?;
    let folder = match &layout.release {
        Some(name) => release_folder(disk, &layout.folder, name)?,
        None => layout.folder.clone(),
    };
    disk.confined(&folder, project)?;
    let placed = place(layout, files)?;
    // The job's own folder or the project folder hold the design: Clear
    // never deletes there.
    let holds_design = folder == layout.job_dir || folder == layout.project_dir;
    let clear = layout.clear && !holds_design;
    let cleared_at = match clear {
        true => Some(clear_disk.clear_allowed(&folder, layout)?),
        false => None,
    };
    writable(disk, &folder, project)?;
    for item in &placed {
        let path = folder.join(&item.relative);
        if let Some(parent) = path.parent() {
            writable(disk, parent, project)?;
        }
        // A folder at an output's name stops the run before anything is
        // written or cleared (Hakan 2026-12-20); `write_placed` checks again.
        disk.refuse_folder(&path)?;
        real_name_writable(disk, &path, &item.shown)?;
    }
    let zip = match layout.zip {
        true => Some(build_zip(disk, &folder, layout, &placed)?),
        false => None,
    };
    disk.make_folders(&folder)?;
    writable(disk, &folder, project)?;
    let mut outputs: Vec<WrittenOutput> = Vec::new();
    let mut written: BTreeSet<String> = BTreeSet::new();
    let mut viewable = Vec::new();
    for Placed {
        relative,
        shown,
        file,
    } in &placed
    {
        let path = folder.join(relative);
        if let Err(why) = write_placed(disk, &path, project, shown, file) {
            return stopped_after(folder, outputs, viewable, None, Vec::new(), Vec::new(), why);
        }
        written.insert(shown.clone());
        let name = shown.rsplit('/').next().unwrap_or(shown);
        if crate::app::gerber_viewer::opens_by_name(name) && !name.ends_with(".zip") {
            viewable.push(shown.clone());
        }
        match outputs.iter_mut().find(|entry| entry.name == file.output) {
            Some(entry) => entry.files.push(shown.clone()),
            None => outputs.push(WrittenOutput {
                name: file.output.clone(),
                files: vec![shown.clone()],
            }),
        }
    }
    let (list, unread) = WrittenList::read(layout.written_lists.as_deref(), &layout.job);
    let mut warnings: Vec<Translatable> = unread.into_iter().collect();
    // Clear deletes last, once the zip is written and the list on disk no
    // longer names its files: what can fail runs before what cannot be
    // undone (Hakan 2026-12-20).
    let kept = kept_by_clear(&written, &folder, zip.as_ref());
    let mut seen = Seen::new();
    let mut doomed = Vec::new();
    if cleared_at.is_some()
        && let Err(why) = clear_disk.walk(
            ClearStep::Find(&mut seen),
            &folder,
            &kept,
            &list,
            &mut doomed,
        )
    {
        return stopped_after(folder, outputs, viewable, None, Vec::new(), warnings, why);
    }
    let mut paths: Vec<PathBuf> = written.iter().map(|shown| folder.join(shown)).collect();
    let zip = match zip {
        Some(zip) => {
            paths.push(zip.path.clone());
            match zip.write(disk) {
                Ok(name) => Some(name),
                Err(why) => {
                    return stopped_after(
                        folder,
                        outputs,
                        viewable,
                        None,
                        Vec::new(),
                        warnings,
                        why,
                    );
                }
            }
        }
        None => None,
    };
    // Every record in the cleared folder is dropped, listed again only when
    // this run wrote it: the files Clear is about to delete, and any listed
    // file already gone when Clear looked, so a file put at such a name later
    // is never taken for the job's (Hakan 2026-12-20).
    let as_read = list;
    let list = as_read.without_below(cleared_at.as_deref());
    if let Err(why) = list.save(&paths) {
        if !doomed.is_empty() {
            let why = Translatable::new(ids::OUTPUT_JOB_PACKAGE_CLEAR_UNLISTED).arg("why", why);
            return stopped_after(folder, outputs, viewable, zip, Vec::new(), warnings, why);
        }
        warnings.push(why);
    }
    let mut removed = Vec::new();
    let deleted = match doomed.is_empty() {
        true => Ok(()),
        false => clear_disk.walk(
            ClearStep::Delete(&seen),
            &folder,
            &kept,
            &as_read,
            &mut removed,
        ),
    };
    removed.sort();
    if let Err(why) = deleted {
        return stopped_after(folder, outputs, viewable, zip, removed, warnings, why);
    }
    Ok(Packaged {
        folder,
        outputs,
        zip,
        removed,
        viewable,
        warnings,
        unfinished: None,
    })
}

/// Write one placed file at `path`, its folder made and checked first.
fn write_placed(
    disk: &dyn PackageDisk,
    path: &Path,
    project: &Path,
    shown: &str,
    file: &JobFile,
) -> Result<(), Translatable> {
    if let Some(parent) = path.parent() {
        disk.make_folders(parent)?;
        writable(disk, parent, project)?;
    }
    disk.refuse_folder(path)?;
    real_name_writable(disk, path, shown)?;
    disk.write(path, file)
}

/// The names Clear keeps in `folder`: this run's files, and its zip when the
/// zip goes inside the folder, written before Clear deletes.
fn kept_by_clear(
    written: &BTreeSet<String>,
    folder: &Path,
    zip: Option<&BuiltZip>,
) -> BTreeSet<String> {
    let inside = zip.filter(|zip| zip.path.parent() == Some(folder));
    written
        .iter()
        .cloned()
        .chain(inside.map(|zip| zip.name.clone()))
        .collect()
}

/// The run stopped with `why` after writing `outputs` and `zip` and Clear
/// deleting `removed`: nothing done is `Err`; otherwise exactly what was
/// done, with why the rest was not (no atomicity across a run's files;
/// Hakan 2026-12-19).
fn stopped_after(
    folder: PathBuf,
    outputs: Vec<WrittenOutput>,
    viewable: Vec<String>,
    zip: Option<String>,
    removed: Vec<String>,
    warnings: Vec<Translatable>,
    why: Translatable,
) -> Result<Packaged, Translatable> {
    if outputs.is_empty() && removed.is_empty() {
        return Err(why);
    }
    Ok(Packaged {
        folder,
        outputs,
        zip,
        removed,
        viewable,
        warnings,
        unfinished: Some(why),
    })
}

/// `Err` when the file at `path` exists and its real name on disk is one
/// [`is_kept`] keeps: the volume resolves an alias the name check cannot
/// see, such as the 8.3 short name `GIT~1` of a `.git` gitfile on Windows,
/// or a link to the project file (#3247). Nothing on disk: `Ok`.
fn real_name_writable(
    disk: &dyn PackageDisk,
    path: &Path,
    shown: &str,
) -> Result<(), Translatable> {
    let Some(real) = disk.real_name(path)? else {
        return Ok(());
    };
    let kept = real
        .file_name()
        .is_none_or(|name| is_kept(&name.to_string_lossy()));
    match kept {
        true => Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_KEPT_ON_DISK)
            .arg("file", shown.to_string())
            .arg("real", real.display().to_string())),
        false => Ok(()),
    }
}

/// `Err` unless `folder`, links followed, is inside the project and in no
/// folder of its own content (`is_owned_folder`): a link into `.git` is
/// refused as the name `.git` is, so no output replaces `.git/HEAD`, and no
/// output replaces a placed image in `assets` (#3247). Checked before
/// anything is written and again after a folder is made.
fn writable(disk: &dyn PackageDisk, folder: &Path, project: &Path) -> Result<(), Translatable> {
    disk.confined(folder, project)?;
    disk.refuse_owned_folder(folder, project)
}

/// A zip built and not yet written.
struct BuiltZip {
    path: PathBuf,
    name: String,
    /// The archive as a file of the run, written as every file is.
    file: JobFile,
}

impl BuiltZip {
    fn write(self, disk: &dyn PackageDisk) -> Result<String, Translatable> {
        real_name_writable(disk, &self.path, &self.name)?;
        disk.write(&self.path, &self.file)?;
        Ok(self.name)
    }
}

/// The run's files as `<folder>.zip`, its entries named as in the folder,
/// with a fixed date so two runs zip the same bytes. It goes beside the
/// folder, or inside it when the folder is the job's own: beside it would be
/// outside the job's folder (#3247).
fn build_zip(
    disk: &dyn PackageDisk,
    folder: &Path,
    layout: &Layout,
    placed: &[Placed],
) -> Result<BuiltZip, Translatable> {
    let name = folder
        .file_name()
        .map(|n| format!("{}.zip", n.to_string_lossy()))
        .ok_or_else(|| {
            Translatable::new(ids::OUTPUT_JOB_PACKAGE_ZIP_NO_NAME)
                .arg("folder", folder.display().to_string())
        })?;
    let beside = folder != layout.job_dir && folder.starts_with(&layout.job_dir);
    let path = match beside {
        true => folder.with_file_name(&name),
        false => folder.join(&name),
    };
    // Inside the folder, the zip would replace an output's file of its name.
    if !beside
        && placed
            .iter()
            .any(|item| item.shown.eq_ignore_ascii_case(&name))
    {
        return Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_ZIP_CLASH).arg("file", name));
    }
    if let Some(parent) = path.parent() {
        writable(disk, parent, &layout.project_dir)?;
    }
    disk.refuse_folder(&path)?;
    real_name_writable(disk, &path, &name)?;
    let failed =
        |e: &dyn std::fmt::Display| io_failed(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED, &path, e);
    // The archive's bytes are shared code (`signex_output::job::zip_files`).
    let entries = placed
        .iter()
        .map(|item| (item.shown.as_str(), item.file.bytes.as_slice()));
    let bytes = signex_output::job::zip_files(entries).map_err(|e| failed(&e))?;
    let file = JobFile {
        output: String::new(),
        file: name.clone(),
        bytes,
    };
    Ok(BuiltZip { path, name, file })
}

#[cfg(test)]
#[path = "package_unit_tests.rs"]
mod tests;
