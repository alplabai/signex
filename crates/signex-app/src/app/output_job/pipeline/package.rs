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
use std::path::{Component, Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};
// The name rules (plain names, kept names, owned folders, the release
// suffixes) are shared code in `signex_types::output_job::placement`; the
// disk checks that use them stay here.
use signex_types::output_job::{
    MAX_SAME_DAY, PlaceRefusal, PlacedName, is_kept, is_owned_folder, is_plain_name, place_name,
    release_candidates,
};

use super::Layout;
use super::disk::{LocalDisk, PackageDisk, io_failed, read_failed};
use super::written::WrittenList;
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::output_job::write::{WrittenOutput, resolved};

/// `path` is a folder where a file goes.
fn is_a_folder(path: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_IS_A_FOLDER).arg("path", path.display().to_string())
}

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
    let candidates = release_candidates(name)
        .map(|candidate| base.join(candidate))
        .collect();
    disk.free(candidates).ok_or_else(|| {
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

/// Write `files` as `layout` lays them out, through `disk`. Every name and
/// folder is checked, and the zip built, before anything is written.
pub(super) fn write_package(
    disk: &dyn PackageDisk,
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
    if clear {
        clear_allowed(&folder, layout)?;
    }
    writable(disk, &folder, project)?;
    for item in &placed {
        let path = folder.join(&item.relative);
        if let Some(parent) = path.parent() {
            writable(disk, parent, project)?;
        }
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
            return stopped_after(folder, outputs, viewable, Vec::new(), Vec::new(), why);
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
    let removed = match clear {
        true => match clear_folder(&folder, &written, &list) {
            (removed, Ok(())) => removed,
            (removed, Err(why)) => {
                return stopped_after(folder, outputs, viewable, removed, warnings, why);
            }
        },
        false => Vec::new(),
    };
    let mut paths: Vec<PathBuf> = written.iter().map(|shown| folder.join(shown)).collect();
    let zip = match zip {
        Some(zip) => {
            paths.push(zip.path.clone());
            match zip.write(disk) {
                Ok(name) => Some(name),
                Err(why) => {
                    return stopped_after(folder, outputs, viewable, removed, warnings, why);
                }
            }
        }
        None => None,
    };
    if let Err(why) = list.save(&paths) {
        warnings.push(why);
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
    if disk.is_dir(path) {
        return Err(is_a_folder(path));
    }
    real_name_writable(disk, path, shown)?;
    disk.write(path, file)
}

/// The run stopped with `why` after writing `outputs` and Clear deleting
/// `removed`: nothing done is `Err`; otherwise exactly what was done, with
/// why the rest was not (no atomicity across a run's files; Hakan
/// 2026-12-19).
fn stopped_after(
    folder: PathBuf,
    outputs: Vec<WrittenOutput>,
    viewable: Vec<String>,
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
        zip: None,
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

/// `path`, links followed ([`resolved`]), below the real project folder on
/// the direct file system; `None` when it is not inside it. Clear's check.
fn real_below(path: &Path, project: &Path) -> Option<PathBuf> {
    LocalDisk.real_below(path, project)
}

/// `Err` unless `folder`, links followed, is inside the project and in no
/// folder of its own content ([`is_owned_folder`]): a link into `.git` is
/// refused as the name `.git` is, so no output replaces `.git/HEAD`, and no
/// output replaces a placed image in `assets` (#3247). Checked before
/// anything is written and again after a folder is made.
fn writable(disk: &dyn PackageDisk, folder: &Path, project: &Path) -> Result<(), Translatable> {
    disk.confined(folder, project)?;
    let in_owned_folder = disk.real_below(folder, project).is_none_or(|below| {
        below.components().any(|part| match part {
            Component::Normal(name) => is_owned_folder(&name.to_string_lossy()),
            _ => true,
        })
    });
    match in_owned_folder {
        true => Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_OWNED_FOLDER)
            .arg("folder", folder.display().to_string())),
        false => Ok(()),
    }
}

/// `Err` when Clear must not run in `folder`: the folder, links followed, is
/// the project folder or the job file's own folder, lies in a dot folder or
/// a folder of the project's own content (`PROJECT_OWNED`), or holds a
/// repository or a project file. Checked before anything is written.
fn clear_allowed(folder: &Path, layout: &Layout) -> Result<(), Translatable> {
    let refused = |why: MessageId| -> Result<(), Translatable> {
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
        return Ok(());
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
    Ok(())
}

/// Delete the files in `folder` and its subfolders, one level deep, that
/// are not in `written` and that an earlier run of the job wrote (`list`,
/// #3275): a file the job never wrote is never deleted. Folders, links, dot
/// names and Signex documents are left as they are. The files deleted, with
/// why the walk stopped when it did not finish.
fn clear_folder(
    folder: &Path,
    written: &BTreeSet<String>,
    list: &WrittenList,
) -> (Vec<String>, Result<(), Translatable>) {
    let mut removed = Vec::new();
    let cleared = clear_into(folder, written, list, &mut removed);
    removed.sort();
    (removed, cleared)
}

/// [`clear_folder`]'s walk, each deleted file added to `removed` as it goes,
/// so a stop part-way still names what was deleted.
fn clear_into(
    folder: &Path,
    written: &BTreeSet<String>,
    list: &WrittenList,
    removed: &mut Vec<String>,
) -> Result<(), Translatable> {
    let listing = |dir: &Path| {
        std::fs::read_dir(dir).map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_LIST_FAILED, dir, &e))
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
                std::fs::remove_file(entry.path()).map_err(|e| {
                    io_failed(ids::OUTPUT_JOB_PACKAGE_DELETE_FAILED, &entry.path(), &e)
                })?;
                removed.push(shown);
            }
        }
        depth = 1;
    }
    Ok(())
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
    if disk.is_dir(&path) {
        return Err(is_a_folder(&path));
    }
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
