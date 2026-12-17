//! Package, the last step of the run: every file written below one folder
//! inside the project, the zip beside it when the profile asks.
//!
//! A job file arrives with a cloned project, so every name and folder it makes
//! is untrusted (#3247). The name rules are shared with the app's Package
//! (`signex_types::output_job::placement`: plain and kept names, the owned
//! folders, the release suffixes); the probes that read the disk (links
//! followed, is it there, is it a folder, make a folder) go through the
//! [`ProjectFiles`] port. `tests/batch_parity/package.rs` in signex-app runs the
//! same refusal cases through the app's Package and through this one.
//!
//! On top of the app's rules, this run never overwrites or deletes: the folder
//! it writes into is empty or new, and a zip that is already there is refused.
//! The checks say so before anything is written; what holds against another
//! run at the same moment is that each write is create-new and the release
//! folder is created exclusively (#3695).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use signex_output::job::zip_files;
use signex_types::output_job::{
    MAX_SAME_DAY, OutputGroup, PlaceRefusal, PlacedName, WrittenOutput, is_kept, is_owned_folder,
    is_plain_name, place_name, release_candidates,
};

use super::plan::Job;
use super::work::Made;
use crate::files::{FileError, ProjectFiles};

/// What Package wrote.
pub(super) struct Packaged {
    /// The folder written, the release folder when there is one.
    pub(super) folder: PathBuf,
    pub(super) outputs: Vec<WrittenOutput>,
    /// The zip, by name.
    pub(super) zip: Option<String>,
}

/// One file of the run, placed in the folder.
struct Placed {
    /// Below the folder.
    relative: PathBuf,
    /// `relative`, `/`-separated.
    shown: String,
    output: String,
    bytes: Vec<u8>,
}

/// The project folder as the run names it, and with its links followed:
/// resolved once per Package, not per check (#3767).
struct Root<'a> {
    dir: &'a Path,
    real: PathBuf,
}

/// A zip built and not yet written.
struct BuiltZip {
    path: PathBuf,
    name: String,
    bytes: Vec<u8>,
}

/// Why Package stopped, and what it had written by then.
pub(super) struct Failure {
    pub(super) reason: String,
    /// Set when at least one file was written before the stop: the folder is
    /// left partly written.
    pub(super) partial: Option<Partial>,
}

/// The files a stopped Package had written: the folder and, by output, the
/// files in it (a zip is not there, as it is written last).
pub(super) struct Partial {
    pub(super) folder: PathBuf,
    pub(super) outputs: Vec<WrittenOutput>,
}

impl From<String> for Failure {
    /// A stop before any file was written.
    fn from(reason: String) -> Self {
        Self {
            reason,
            partial: None,
        }
    }
}

impl Failure {
    /// A stop after `outputs` were written to `folder`.
    fn after(reason: String, folder: &Path, outputs: &[WrittenOutput]) -> Self {
        let partial = (!outputs.is_empty()).then(|| Partial {
            folder: folder.to_path_buf(),
            outputs: outputs.to_vec(),
        });
        Self { reason, partial }
    }
}

/// Write `made` as `job` lays them out below the project folder
/// `project_dir`. Every name and folder is checked, and the zip built, before
/// anything is written. `Err` is the reason the run stopped, with the files
/// written by then when it stopped part way.
pub(super) fn write(
    files: &dyn ProjectFiles,
    job: &Job,
    project_dir: &Path,
    made: Vec<Made>,
    groups: &BTreeMap<String, OutputGroup>,
) -> Result<Packaged, Failure> {
    plain_below(&job.target, project_dir)?;
    let root = Root {
        dir: project_dir,
        real: files
            .resolve(project_dir)
            .ok_or_else(|| outside(&job.target, project_dir))?,
    };
    let root = &root;
    confined(files, &job.target, root)?;
    let group_folders = job.run.packaging.group_folders;
    let placed = place(group_folders.then_some(groups), made)?;
    let (folder, zip) = match &job.release {
        Some(name) => claim_release(files, job, root, name, &placed)?,
        None => {
            let zip = check_folder(files, &job.target, job, root, &placed)?;
            make_folder(files, &job.target)?;
            (job.target.clone(), zip)
        }
    };
    writable(files, &folder, root)?;
    let mut outputs: Vec<WrittenOutput> = Vec::new();
    for item in &placed {
        put(files, &folder, root, item)
            .map_err(|reason| Failure::after(reason, &folder, &outputs))?;
        match outputs.iter_mut().find(|entry| entry.name == item.output) {
            Some(entry) => entry.files.push(item.shown.clone()),
            None => outputs.push(WrittenOutput {
                name: item.output.clone(),
                files: vec![item.shown.clone()],
            }),
        }
    }
    let zip = match zip {
        Some(zip) => {
            put_zip(files, &zip).map_err(|reason| Failure::after(reason, &folder, &outputs))?;
            Some(zip.name)
        }
        None => None,
    };
    Ok(Packaged {
        folder,
        outputs,
        zip,
    })
}

/// Every check of writing `placed` into `folder`, with nothing written: the
/// folder and each file's own, and the zip built when the profile asks.
fn check_folder(
    files: &dyn ProjectFiles,
    folder: &Path,
    job: &Job,
    root: &Root,
    placed: &[Placed],
) -> Result<Option<BuiltZip>, String> {
    writable(files, folder, root)?;
    empty_or_new(files, folder)?;
    for item in placed {
        let path = folder.join(&item.relative);
        if let Some(parent) = path.parent() {
            writable(files, parent, root)?;
        }
        real_name_writable(files, &path, &item.shown)?;
    }
    match job.run.packaging.zip {
        true => build_zip(files, folder, job, root, placed).map(Some),
        false => Ok(None),
    }
}

/// Write one placed file into `folder`, its folders made and re-checked first.
/// The write is create-new, so whatever is at the name by then (another run's
/// file, a link) is refused and kept.
fn put(files: &dyn ProjectFiles, folder: &Path, root: &Root, item: &Placed) -> Result<(), String> {
    let path = folder.join(&item.relative);
    if let Some(parent) = path.parent() {
        make_folder(files, parent)?;
        writable(files, parent, root)?;
    }
    if files.is_folder(&path) {
        return Err(format!("{} is a folder, not a file", path.display()));
    }
    files
        .write_new(&path, &item.bytes)
        .map_err(|why| match why {
            FileError::AlreadyExists => already_there(&path),
            why => format!("cannot write {}: {why}", path.display()),
        })
}

/// Write the zip, create-new as [`put`] writes a file.
fn put_zip(files: &dyn ProjectFiles, zip: &BuiltZip) -> Result<(), String> {
    files
        .write_new(&zip.path, &zip.bytes)
        .map_err(|why| match why {
            FileError::AlreadyExists => format!("the zip {}", already_there(&zip.path)),
            why => format!("cannot write {}: {why}", zip.path.display()),
        })
}

fn already_there(path: &Path) -> String {
    format!(
        "{} is already there; signex-batch replaces no file",
        path.display()
    )
}

/// `Err` when `folder`, below the project folder, has a part that is not one
/// plain name (`--out` is typed; the job's own folder is checked when it is
/// read). A folder not below the project is [`confined`]'s to refuse.
fn plain_below(folder: &Path, project: &Path) -> Result<(), String> {
    let Ok(below) = folder.strip_prefix(project) else {
        return Ok(());
    };
    for part in below.components() {
        if let Component::Normal(name) = part
            && !is_plain_name(&name.to_string_lossy())
        {
            return Err(format!(
                "the folder {} must be a plain folder name below the project, with no trailing dot or space and no drive",
                folder.display()
            ));
        }
    }
    Ok(())
}

/// `Err` unless `folder`, links followed, is inside the project folder.
fn confined(files: &dyn ProjectFiles, folder: &Path, root: &Root) -> Result<(), String> {
    match files.resolve(folder) {
        Some(at) if at.starts_with(&root.real) => Ok(()),
        _ => Err(outside(folder, root.dir)),
    }
}

fn outside(folder: &Path, project: &Path) -> String {
    format!(
        "the folder {} is not inside the project folder {}",
        folder.display(),
        project.display()
    )
}

/// `path`, links followed, below the project folder; `None` when it is not
/// inside it.
fn real_below(files: &dyn ProjectFiles, path: &Path, root: &Root) -> Option<PathBuf> {
    let at = files.resolve(path)?;
    at.strip_prefix(&root.real).ok().map(Path::to_path_buf)
}

/// `Err` unless `folder`, links followed, is inside the project and in no
/// folder of its own content ([`is_owned_folder`]): a link into `.git` is
/// refused as the name `.git` is, and no output replaces a placed image in
/// `assets`. Checked before anything is written and again after a folder is
/// made.
fn writable(files: &dyn ProjectFiles, folder: &Path, root: &Root) -> Result<(), String> {
    confined(files, folder, root)?;
    let in_owned_folder = real_below(files, folder, root).is_none_or(|below| {
        below.components().any(|part| match part {
            Component::Normal(name) => is_owned_folder(&name.to_string_lossy()),
            _ => true,
        })
    });
    match in_owned_folder {
        true => Err(format!(
            "the folder {} is, or is below, a folder of the project's own content (a dot folder, assets, notebook, library, libraries or reuse-blocks); nothing is written there",
            folder.display()
        )),
        false => Ok(()),
    }
}

/// `Err` when the file at `path` exists and its real name on disk is one
/// [`is_kept`] keeps: the volume resolves an alias the name check cannot see,
/// such as a link to the project file. Nothing there: `Ok`.
fn real_name_writable(files: &dyn ProjectFiles, path: &Path, shown: &str) -> Result<(), String> {
    if !files.has_entry(path) {
        return Ok(());
    }
    let real = files
        .resolve(path)
        .ok_or_else(|| format!("{} cannot be read", path.display()))?;
    let kept = real
        .file_name()
        .is_none_or(|name| is_kept(&name.to_string_lossy()));
    match kept {
        true => Err(format!(
            "{shown} is, on disk, {}, which an export never replaces",
            real.display()
        )),
        false => Ok(()),
    }
}

/// Make the release folder below the job's target: `name`, else the first of
/// `name-2`, ... `name-99` that is not there, so a second run on the same day
/// never writes into the first one's folder. The folder is checked
/// ([`check_folder`], whose zip is handed back) and then created exclusively;
/// one that another run makes in between counts as there, and the next name is
/// tried.
fn claim_release(
    files: &dyn ProjectFiles,
    job: &Job,
    root: &Root,
    name: &str,
    placed: &[Placed],
) -> Result<(PathBuf, Option<BuiltZip>), String> {
    let base = &job.target;
    if !is_plain_name(name) {
        return Err(format!(
            "the release folder name {name:?} is not one plain name"
        ));
    }
    for candidate in release_candidates(name) {
        let folder = base.join(candidate);
        if files.has_entry(&folder) {
            continue;
        }
        let zip = check_folder(files, &folder, job, root, placed)?;
        make_folder(files, base)?;
        match files.create_new_folder(&folder) {
            Ok(()) => return Ok((folder, zip)),
            Err(FileError::AlreadyExists) => continue,
            Err(why) => return Err(not_made(&folder, &why)),
        }
    }
    Err(format!(
        "the release folders {name} to {name}-{MAX_SAME_DAY} are all there in {}",
        base.display()
    ))
}

/// Place every file below the folder; `Err` for a name that is not inside it,
/// for two files on one name (any case), and for a name with a part an export
/// never writes ([`is_kept`]): a `.git` gitfile or a `.snx*` document would be
/// replaced by it. `groups` puts each output in its group's folder.
fn place(
    groups: Option<&BTreeMap<String, OutputGroup>>,
    made: Vec<Made>,
) -> Result<Vec<Placed>, String> {
    let mut placed: Vec<Placed> = Vec::with_capacity(made.len());
    let mut names: BTreeSet<String> = BTreeSet::new();
    for file in made {
        let group = groups
            .and_then(|groups| groups.get(&file.output))
            .map(|group| group.folder());
        let PlacedName { relative, shown } =
            place_name(&file.file, group).map_err(|refusal| match refusal {
                PlaceRefusal::NotAFileName(file) => {
                    format!("{file:?} is not a file name inside the folder")
                }
                PlaceRefusal::KeptName(shown) => format!(
                    "{shown} is a name an export never writes (a dot name or a Signex document)"
                ),
            })?;
        if !names.insert(shown.to_lowercase()) {
            return Err(format!("two outputs write the file {shown}"));
        }
        placed.push(Placed {
            relative,
            shown,
            output: file.output,
            bytes: file.bytes,
        });
    }
    Ok(placed)
}

/// `Err` unless `folder` is new or empty: this run writes into nothing that
/// already holds files, so it never replaces one.
fn empty_or_new(files: &dyn ProjectFiles, folder: &Path) -> Result<(), String> {
    if !files.has_entry(folder) {
        return Ok(());
    }
    if !files.is_folder(folder) {
        return Err(format!("{} is not a folder", folder.display()));
    }
    match files.list(folder) {
        Ok(entries) if entries.is_empty() => Ok(()),
        Err(FileError::NotFound) => Ok(()),
        Ok(_) => Err(format!(
            "the folder {} is not empty; signex-batch writes only into an empty or new folder",
            folder.display()
        )),
        Err(why) => Err(format!("cannot list {}: {why}", folder.display())),
    }
}

fn make_folder(files: &dyn ProjectFiles, folder: &Path) -> Result<(), String> {
    files
        .create_folder(folder)
        .map_err(|why| not_made(folder, &why))
}

fn not_made(folder: &Path, why: &FileError) -> String {
    format!("could not make the folder {}: {why}", folder.display())
}

/// The run's files as `<folder>.zip`, its entries named as in the folder. It
/// goes beside the folder, or inside it when the folder is not below the
/// job's own: beside it would be outside the folder the job names. A zip that
/// is already there is refused: this run replaces nothing.
fn build_zip(
    files: &dyn ProjectFiles,
    folder: &Path,
    job: &Job,
    root: &Root,
    placed: &[Placed],
) -> Result<BuiltZip, String> {
    let name = folder
        .file_name()
        .map(|name| format!("{}.zip", name.to_string_lossy()))
        .ok_or_else(|| format!("{} has no name to name a zip by", folder.display()))?;
    let beside = folder != job.dir && folder.starts_with(&job.dir);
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
        return Err(format!(
            "an output is named {name}, which the zip would replace"
        ));
    }
    if let Some(parent) = path.parent() {
        writable(files, parent, root)?;
    }
    if files.is_folder(&path) {
        return Err(format!("{} is a folder, not a file", path.display()));
    }
    real_name_writable(files, &path, &name)?;
    if files.has_entry(&path) {
        return Err(format!("the zip {}", already_there(&path)));
    }
    let entries = placed
        .iter()
        .map(|item| (item.shown.as_str(), item.bytes.as_slice()));
    let bytes = zip_files(entries)
        .map_err(|why| format!("cannot build the zip {}: {why}", path.display()))?;
    Ok(BuiltZip { path, name, bytes })
}
