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
//! "Package".

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};
use signex_types::output_job::is_plain_name;

use super::Layout;
use super::written::WrittenList;
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::output_job::write::{WrittenOutput, resolved};

/// The most release folders of one name a day takes (`-2`, `-3`, ...).
const MAX_SAME_DAY: usize = 99;

/// Folders of a project that hold its own content (placed images and fonts,
/// the notebook, libraries, reuse blocks): a run never writes or clears in
/// or below one.
const PROJECT_OWNED: [&str; 5] = ["assets", "notebook", "library", "libraries", "reuse-blocks"];

/// An IO step on `path` failed; `error` is the OS's line.
fn io_failed(id: MessageId, path: &Path, error: &dyn std::fmt::Display) -> Translatable {
    Translatable::new(id)
        .arg("path", path.display().to_string())
        .arg("error", error.to_string())
}

/// `path` could not be read; `error` is the OS's line.
fn read_failed(path: &Path, error: &std::io::Error) -> Translatable {
    io_failed(ids::OUTPUT_JOB_PACKAGE_READ_FAILED, path, error)
}

/// `path` is a folder where a file goes.
fn is_a_folder(path: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_IS_A_FOLDER).arg("path", path.display().to_string())
}

/// The export writer's folder check. Its one reason is "not inside the
/// project folder", said here from the catalog.
fn confined(folder: &Path, project: &Path) -> Result<(), Translatable> {
    crate::app::output_job::write::confined(folder, project).map_err(|_| {
        Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_PROJECT)
            .arg("folder", folder.display().to_string())
            .arg("project", project.display().to_string())
    })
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
}

/// One file of the run, placed in the folder.
struct Placed {
    /// Below the folder.
    relative: PathBuf,
    /// `relative`, `/`-separated.
    shown: String,
    file: JobFile,
}

/// A name the run writes under its folder, `/`-separated, with every part a
/// plain name. A part ending in a dot or a space is not one: Windows drops
/// those, so `ProjectA.snxprj.` would write the project file (#3247).
fn plain_relative(name: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for part in name.split('/') {
        let plain = !part.is_empty()
            && part != "."
            && part != ".."
            && !part.ends_with(['.', ' '])
            && !part.contains(['\\', ':'])
            && Path::new(part)
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

/// The release folder under `base`: `name`, else the first of `name-2`,
/// `name-3`, ... that does not exist, so a second run on the same day never
/// writes into the first one's folder. `name` must be one plain name.
fn release_folder(base: &Path, name: &str) -> Result<PathBuf, Translatable> {
    if !is_plain_name(name) {
        return Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_RELEASE_NOT_PLAIN)
            .arg("name", format!("{name:?}")));
    }
    let first = base.join(name);
    if !first.exists() {
        return Ok(first);
    }
    (2..=MAX_SAME_DAY)
        .map(|n| base.join(format!("{name}-{n}")))
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| {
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
        let inner = plain_relative(&file.file).ok_or_else(|| {
            Translatable::new(ids::OUTPUT_JOB_PACKAGE_NOT_A_FILE_NAME)
                .arg("file", file.file.clone())
        })?;
        let group = layout
            .groups
            .as_ref()
            .and_then(|groups| groups.get(&file.output))
            .map(|group| group.folder());
        let relative = match group {
            Some(group) => Path::new(group).join(inner),
            None => inner,
        };
        let shown = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        if relative
            .components()
            .any(|part| is_kept(&part.as_os_str().to_string_lossy()))
        {
            return Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_KEPT_NAME).arg("file", shown));
        }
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

/// Write `files` as `layout` lays them out. Every name and folder is
/// checked, and the zip built, before anything is written.
pub(super) fn write_package(
    layout: &Layout,
    files: Vec<JobFile>,
) -> Result<Packaged, Translatable> {
    let project = &layout.project_dir;
    confined(&layout.folder, project)?;
    let folder = match &layout.release {
        Some(name) => release_folder(&layout.folder, name)?,
        None => layout.folder.clone(),
    };
    confined(&folder, project)?;
    let placed = place(layout, files)?;
    // The job's own folder or the project folder hold the design: Clear
    // never deletes there.
    let holds_design = folder == layout.job_dir || folder == layout.project_dir;
    let clear = layout.clear && !holds_design;
    if clear {
        clear_allowed(&folder, layout)?;
    }
    writable(&folder, project)?;
    for item in &placed {
        let path = folder.join(&item.relative);
        if let Some(parent) = path.parent() {
            writable(parent, project)?;
        }
        real_name_writable(&path, &item.shown)?;
    }
    let zip = match layout.zip {
        true => Some(build_zip(&folder, layout, &placed)?),
        false => None,
    };
    std::fs::create_dir_all(&folder)
        .map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_FOLDER_FAILED, &folder, &e))?;
    writable(&folder, project)?;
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
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_FOLDER_FAILED, parent, &e))?;
            writable(parent, project)?;
        }
        if path.is_dir() {
            return Err(is_a_folder(&path));
        }
        real_name_writable(&path, shown)?;
        signex_types::atomic_io::atomic_write(&path, &file.bytes)
            .map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED, &path, &e))?;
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
        true => clear_folder(&folder, &written, &list)?,
        false => Vec::new(),
    };
    let mut paths: Vec<PathBuf> = written.iter().map(|shown| folder.join(shown)).collect();
    let zip = match zip {
        Some(zip) => {
            paths.push(zip.path.clone());
            Some(zip.write()?)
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
    })
}

/// Whether a folder or file name is one Clear leaves alone: a dot name
/// (`.git`, `.signex`, `.gitignore`) or a Signex document (`.snx*`).
fn is_kept(name: &str) -> bool {
    name.starts_with('.') || is_design_file(name)
}

/// `Err` when the file at `path` exists and its real name on disk is one
/// [`is_kept`] keeps: the volume resolves an alias the name check cannot
/// see, such as the 8.3 short name `GIT~1` of a `.git` gitfile on Windows,
/// or a link to the project file (#3247). Nothing on disk: `Ok`.
fn real_name_writable(path: &Path, shown: &str) -> Result<(), Translatable> {
    if std::fs::symlink_metadata(path).is_err() {
        return Ok(());
    }
    let real = std::fs::canonicalize(path).map_err(|e| read_failed(path, &e))?;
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

/// `path`, links followed ([`resolved`]), below the real project folder;
/// `None` when it is not inside it.
fn real_below(path: &Path, project: &Path) -> Option<PathBuf> {
    let at = resolved(path)?;
    let root = std::fs::canonicalize(project).ok()?;
    at.strip_prefix(&root).ok().map(Path::to_path_buf)
}

/// Whether a folder name below the project holds the project's own files: a
/// dot folder (`.git`, `.signex`) or one of [`PROJECT_OWNED`].
fn is_owned_folder(name: &str) -> bool {
    name.starts_with('.') || PROJECT_OWNED.iter().any(|o| name.eq_ignore_ascii_case(o))
}

/// `Err` unless `folder`, links followed, is inside the project and in no
/// folder of its own content ([`is_owned_folder`]): a link into `.git` is
/// refused as the name `.git` is, so no output replaces `.git/HEAD`, and no
/// output replaces a placed image in `assets` (#3247). Checked before
/// anything is written and again after a folder is made.
fn writable(folder: &Path, project: &Path) -> Result<(), Translatable> {
    confined(folder, project)?;
    let in_owned_folder = real_below(folder, project).is_none_or(|below| {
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
/// a folder of the project's own content ([`PROJECT_OWNED`]), or holds a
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
/// names and Signex documents are left as they are.
fn clear_folder(
    folder: &Path,
    written: &BTreeSet<String>,
    list: &WrittenList,
) -> Result<Vec<String>, Translatable> {
    let mut removed = Vec::new();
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
    removed.sort();
    Ok(removed)
}

/// A Signex document (`.snx*`), which Clear never deletes.
fn is_design_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.get(..3)
                .is_some_and(|head| head.eq_ignore_ascii_case("snx"))
        })
}

/// A zip built and not yet written.
struct BuiltZip {
    path: PathBuf,
    name: String,
    bytes: Vec<u8>,
}

impl BuiltZip {
    fn write(self) -> Result<String, Translatable> {
        real_name_writable(&self.path, &self.name)?;
        signex_types::atomic_io::atomic_write(&self.path, &self.bytes)
            .map_err(|e| io_failed(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED, &self.path, &e))?;
        Ok(self.name)
    }
}

/// The run's files as `<folder>.zip`, its entries named as in the folder,
/// with a fixed date so two runs zip the same bytes. It goes beside the
/// folder, or inside it when the folder is the job's own: beside it would be
/// outside the job's folder (#3247).
fn build_zip(folder: &Path, layout: &Layout, placed: &[Placed]) -> Result<BuiltZip, Translatable> {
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
        writable(parent, &layout.project_dir)?;
    }
    if path.is_dir() {
        return Err(is_a_folder(&path));
    }
    real_name_writable(&path, &name)?;
    let failed =
        |e: &dyn std::fmt::Display| io_failed(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED, &path, e);
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for item in placed {
        writer
            .start_file(item.shown.as_str(), options)
            .map_err(|e| failed(&e))?;
        writer.write_all(&item.file.bytes).map_err(|e| failed(&e))?;
    }
    let bytes = writer.finish().map_err(|e| failed(&e))?.into_inner();
    Ok(BuiltZip { path, name, bytes })
}

#[cfg(test)]
#[path = "package_unit_tests.rs"]
mod tests;
