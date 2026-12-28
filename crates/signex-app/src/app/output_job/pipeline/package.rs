//! Package, the last step of a run (mockup row 114, "Output container"):
//! every file into the job's folder (a release folder named with the
//! revision and the date, one subfolder per group when asked), a zip of the
//! run beside it, and the files earlier runs of the job wrote and this one
//! did not cleared when asked (`written.rs`, #3275). This file lays the
//! package out before anything is asked of the store and says what came of
//! it after; `package_steps.rs` runs it. A job file arrives with a cloned
//! project, so every name in it is untrusted (#3247). Rules:
//! docs/OUTPUT_JOBS.md, "Package".

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_i18n::{Translatable, ids};
use signex_io::{
    OldFile, OutputsCleared, PackageClear, PackageFile, PackageWrite, PackageWritten, PackageZip,
};
// The name rules (plain names, kept names, the release suffixes) are shared
// code in `signex_types::output_job::placement`; the checks on the disk are
// the store's (`ArtifactSink::write_package`).
use signex_types::output_job::{
    PlaceRefusal, PlacedName, is_plain_name, place_name, release_candidates,
};

use super::Layout;
use super::package_work::PackageKeys;
use super::refusals::{Places, io_failed, read_failed};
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

impl Packaged {
    /// The run stopped with `why`: nothing written or deleted is `Err`;
    /// otherwise exactly what was done, with why the rest was not (no
    /// atomicity across a run's files; Hakan 2026-12-19).
    fn stopped(self, why: Translatable) -> Result<Self, Translatable> {
        if self.outputs.is_empty() && self.removed.is_empty() {
            return Err(why);
        }
        Ok(Self {
            unfinished: Some(why),
            ..self
        })
    }
}

/// What comes after a step of a package.
pub(super) enum Next {
    /// The run ended.
    Ended(Result<Packaged, Translatable>),
    /// It goes on with what it wrote.
    GoesOn(Box<Landed>),
}

/// One file of the run and its place below the folder, `/`-separated.
#[derive(Clone)]
struct PlacedFile {
    output: String,
    shown: String,
}

/// What a run keeps of its package while the store writes it.
#[derive(Clone)]
pub(super) struct PackagePlan {
    layout: Layout,
    keys: PackageKeys,
    files: Vec<PlacedFile>,
    /// Why the run writes nothing, said when the store finds nothing wrong
    /// with its folder first.
    refusal: Option<Translatable>,
    /// The files earlier runs wrote, and why the list could not be read.
    list: WrittenList,
    unread: Option<Translatable>,
    is_clearing: bool,
}

/// The files of a run, ready to write.
struct Contents {
    files: Vec<PlacedFile>,
    package: Vec<PackageFile>,
    zip: Option<PackageZip>,
}

/// Lay `files` out as `layout` says, and build the zip: the whole package is
/// made before anything is asked of the store. `refused` is why the run was
/// not admitted whole. Blocking: it reads the written-files list.
pub(super) fn plan(
    layout: Layout,
    keys: PackageKeys,
    files: Vec<JobFile>,
    refused: Option<Translatable>,
) -> (PackageWrite, PackagePlan) {
    let (list, unread) = WrittenList::read(layout.written_lists.as_deref(), &layout.job);
    let contents = contents(&layout, &keys, files);
    let (contents, refusal) = match (contents, refused) {
        (Ok(contents), None) => (contents, None),
        (Err(why), _) | (Ok(_), Some(why)) => (Contents::none(), Some(why)),
    };
    let release = match &layout.release {
        Some(name) if is_plain_name(name) => release_candidates(name).collect(),
        _ => Vec::new(),
    };
    let write = PackageWrite {
        project: keys.project.clone(),
        folder: keys.folder.clone(),
        release,
        files: contents.package,
        zip: contents.zip,
        clear: clear_of(&layout, &keys, &list),
        is_check_only: refusal.is_some(),
    };
    let plan = PackagePlan {
        is_clearing: write.clear.is_some(),
        layout,
        keys,
        files: contents.files,
        refusal,
        list,
        unread,
    };
    (write, plan)
}

impl Contents {
    fn none() -> Self {
        Self {
            files: Vec::new(),
            package: Vec::new(),
            zip: None,
        }
    }
}

/// The run's files placed and zipped; `Err` for a name a run never writes.
fn contents(
    layout: &Layout,
    keys: &PackageKeys,
    files: Vec<JobFile>,
) -> Result<Contents, Translatable> {
    if let Some(name) = &layout.release
        && !is_plain_name(name)
    {
        return Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_RELEASE_NOT_PLAIN)
            .arg("name", format!("{name:?}")));
    }
    let placed = place(layout, files)?;
    let zip = match layout.zip {
        true => Some(zip_of(layout, keys, &placed)?),
        false => None,
    };
    let (files, package) = placed.into_iter().unzip();
    Ok(Contents {
        files,
        package,
        zip,
    })
}

/// Place every file below the folder; `Err` for a name that is not inside
/// it, for two files on one name (any case), and for a name with a part
/// Clear keeps (`is_kept`): a `.git` gitfile or a `.snx*` document would be
/// replaced by an export (#3247).
fn place(
    layout: &Layout,
    files: Vec<JobFile>,
) -> Result<Vec<(PlacedFile, PackageFile)>, Translatable> {
    let mut placed = Vec::with_capacity(files.len());
    let mut names: BTreeSet<String> = BTreeSet::new();
    for file in files {
        let group = layout
            .groups
            .as_ref()
            .and_then(|groups| groups.get(&file.output))
            .map(|group| group.folder());
        let PlacedName { shown, .. } =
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
        let own = PlacedFile {
            output: file.output,
            shown: shown.clone(),
        };
        let package = PackageFile {
            name: shown,
            bytes: file.bytes,
        };
        placed.push((own, package));
    }
    Ok(placed)
}

/// The zip of the folder at `folder`, by name.
pub(super) fn zip_name(folder: &Path) -> Option<String> {
    let name = folder.file_name()?;
    Some(format!("{}.zip", name.to_string_lossy()))
}

/// The run's files zipped, its entries named as in the folder, with a fixed
/// date so two runs zip the same bytes.
fn zip_of(
    layout: &Layout,
    keys: &PackageKeys,
    placed: &[(PlacedFile, PackageFile)],
) -> Result<PackageZip, Translatable> {
    let folder = &layout.folder;
    let name = zip_name(folder).ok_or_else(|| {
        Translatable::new(ids::OUTPUT_JOB_PACKAGE_ZIP_NO_NAME)
            .arg("folder", folder.display().to_string())
    })?;
    // The archive's bytes are shared code (`signex_output::job::zip_files`).
    let entries = placed
        .iter()
        .map(|(_, file)| (file.name.as_str(), file.bytes.as_slice()));
    let bytes = signex_output::job::zip_files(entries).map_err(|error| {
        io_failed(
            ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED,
            &folder.with_file_name(name),
            &error,
        )
    })?;
    Ok(PackageZip {
        bytes,
        beside: keys.zip_beside.clone(),
    })
}

/// What Clear looks for, when the run clears. The job's own folder and the
/// project folder hold the design: Clear never deletes there. A release
/// folder is new, so it holds no earlier file.
fn clear_of(layout: &Layout, keys: &PackageKeys, list: &WrittenList) -> Option<PackageClear> {
    let is_release = layout.release.is_some();
    let holds_design =
        !is_release && (layout.folder == layout.job_dir || layout.folder == layout.project_dir);
    (layout.clear && !holds_design).then(|| PackageClear {
        job_folder: keys.job_folder.clone(),
        listed: match is_release {
            true => BTreeSet::new(),
            false => list.names_below(&layout.folder),
        },
    })
}

impl PackagePlan {
    /// The run after the store answered `done`.
    pub(super) fn landed(self, done: PackageWritten) -> Next {
        // The list is read for what follows the files: a run that stops
        // among them says nothing of it.
        let warnings = match done.landed == self.files.len() {
            true => self.unread.iter().cloned().collect(),
            false => Vec::new(),
        };
        let folder = self.folder_written(&done);
        let packaged = Packaged {
            outputs: self.outputs(done.landed),
            zip: match done.is_zip_written {
                true => zip_name(&folder),
                false => None,
            },
            removed: Vec::new(),
            viewable: self.viewable(done.landed),
            warnings,
            unfinished: None,
            folder,
        };
        let places = Places {
            layout: &self.layout,
            keys: &self.keys,
        };
        let stop = done.stop.map(|stop| places.stopped(stop, &done.folder));
        if let Some(why) = stop.or(self.refusal) {
            return Next::Ended(packaged.stopped(why));
        }
        Next::GoesOn(Box::new(Landed {
            is_clearing: self.is_clearing,
            packaged,
            old: done.old,
            folder: done.folder,
            layout: self.layout,
            keys: self.keys,
            list: self.list,
        }))
    }

    /// Why the run writes nothing where no artifact sink is installed.
    pub(super) fn no_sink(&self) -> Translatable {
        let folder = &self.layout.folder;
        let asked_first = match &self.keys.zip_beside {
            Some(_) => folder.parent().unwrap_or(folder),
            None => folder,
        };
        read_failed(asked_first, &"no artifact sink is installed")
    }

    /// The path of the folder `done` wrote.
    fn folder_written(&self, done: &PackageWritten) -> PathBuf {
        let base = &self.layout.folder;
        match done.folder == self.keys.folder {
            true => base.clone(),
            false => base.join(Places::shown(&done.folder, &self.keys.folder)),
        }
    }

    /// The first `landed` files, by output.
    fn outputs(&self, landed: usize) -> Vec<WrittenOutput> {
        let mut outputs: Vec<WrittenOutput> = Vec::new();
        for PlacedFile { output, shown } in self.files.iter().take(landed) {
            match outputs.iter_mut().find(|entry| entry.name == *output) {
                Some(entry) => entry.files.push(shown.clone()),
                None => outputs.push(WrittenOutput {
                    name: output.clone(),
                    files: vec![shown.clone()],
                }),
            }
        }
        outputs
    }

    /// Those of the first `landed` files the Gerber Viewer reads.
    fn viewable(&self, landed: usize) -> Vec<String> {
        let files = self.files.iter().take(landed).map(|file| &file.shown);
        files
            .filter(|shown| {
                let name = shown.rsplit('/').next().unwrap_or(shown);
                crate::app::gerber_viewer::opens_by_name(name) && !name.ends_with(".zip")
            })
            .cloned()
            .collect()
    }
}

/// A package written whole, before Clear.
#[derive(Clone)]
pub(super) struct Landed {
    packaged: Packaged,
    folder: signex_io::StoreKey,
    /// The files of earlier runs Clear is to delete.
    pub(super) old: Vec<OldFile>,
    layout: Layout,
    keys: PackageKeys,
    list: WrittenList,
    is_clearing: bool,
}

impl Landed {
    /// Keep the list of written files. In a run that clears, every record in
    /// the cleared folder is dropped, listed again only when this run wrote
    /// it: the files Clear is about to delete, and any listed file already
    /// gone when Clear looked, so a file put at such a name later is never
    /// taken for the job's (Hakan 2026-12-20). Blocking.
    pub(super) fn keep_list(mut self: Box<Self>) -> Next {
        match self.save_list() {
            Err(why) if !self.old.is_empty() => {
                let why = Translatable::new(ids::OUTPUT_JOB_PACKAGE_CLEAR_UNLISTED).arg("why", why);
                return Next::Ended(self.packaged.stopped(why));
            }
            Err(why) => self.packaged.warnings.push(why),
            Ok(()) => {}
        }
        match self.old.is_empty() {
            true => Next::Ended(Ok(self.packaged)),
            false => Next::GoesOn(self),
        }
    }

    fn save_list(&self) -> Result<(), Translatable> {
        let folder = &self.packaged.folder;
        let cleared = match self.is_clearing {
            true => Some(std::fs::canonicalize(folder).map_err(|e| read_failed(folder, &e))?),
            false => None,
        };
        let list = self.list.without_below(cleared.as_deref());
        list.save(&self.written_paths())
    }

    /// The files and the zip this run wrote.
    fn written_paths(&self) -> Vec<PathBuf> {
        let folder = &self.packaged.folder;
        let files = self.packaged.outputs.iter().flat_map(|out| &out.files);
        let zip = self.packaged.zip.as_ref().map(|name| {
            // Beside the job's own folder would be outside it (#3247).
            match *folder == self.layout.job_dir {
                true => folder.join(name),
                false => folder.with_file_name(name),
            }
        });
        files.map(|shown| folder.join(shown)).chain(zip).collect()
    }

    /// The run's end after Clear answered `cleared`.
    pub(super) fn cleared(self, cleared: OutputsCleared) -> Result<Packaged, Translatable> {
        let mut removed: Vec<String> = cleared
            .removed
            .iter()
            .map(|key| Places::shown(key, &self.folder))
            .collect();
        removed.sort();
        let packaged = Packaged {
            removed,
            ..self.packaged
        };
        let places = Places {
            layout: &self.layout,
            keys: &self.keys,
        };
        match cleared.stop {
            Some(stop) => packaged.stopped(places.not_deleted(&stop.at, &stop.failure)),
            None => Ok(packaged),
        }
    }

    /// The run's end when what follows the files stopped with `why`.
    pub(super) fn stopped(self, why: Translatable) -> Result<Packaged, Translatable> {
        self.packaged.stopped(why)
    }
}

#[cfg(all(test, unix))]
#[path = "clear_tests.rs"]
mod clear_tests;

#[cfg(test)]
#[path = "package_unit_tests.rs"]
mod tests;
