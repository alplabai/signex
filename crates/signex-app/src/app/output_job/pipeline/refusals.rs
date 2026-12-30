//! What a package says when it stops: the store's answer worded for the
//! person, with the paths of the run.

use std::path::{Path, PathBuf};

use signex_i18n::{MessageId, Translatable, ids};
use signex_io::{ClearRefusal, Failure, PackageStep, PackageStop, StoreKey};
use signex_types::output_job::MAX_SAME_DAY;

use super::Layout;
use super::package::zip_name;
use super::package_work::PackageKeys;
use crate::app::store_failure::failure_text as store_failure_text;

/// What a refused reference of the run is said to lie outside of.
const REACH: &str = "the project folders this run may write";

/// An IO step on `path` failed; `error` is the OS's line.
pub(super) fn io_failed(id: MessageId, path: &Path, error: &dyn std::fmt::Display) -> Translatable {
    Translatable::new(id)
        .arg("path", path.display().to_string())
        .arg("error", error.to_string())
}

/// `path` could not be read; `error` is the OS's line.
pub(super) fn read_failed(path: &Path, error: &dyn std::fmt::Display) -> Translatable {
    io_failed(ids::OUTPUT_JOB_PACKAGE_READ_FAILED, path, error)
}

/// `path` is a folder where a file goes.
pub(super) fn is_a_folder(path: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_IS_A_FOLDER).arg("path", path.display().to_string())
}

/// `folder` is not inside the project folder `project`.
pub(super) fn outside_project(folder: &Path, project: &Path) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_PROJECT)
        .arg("folder", folder.display().to_string())
        .arg("project", project.display().to_string())
}

/// The run was not admitted for writing.
pub(super) fn not_admitted(why: &dyn std::fmt::Display) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_NOT_ADMITTED).arg("why", why.to_string())
}

/// No answer came back, so what was done is not known.
pub(super) fn unfinished(error: String) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_UNFINISHED).arg("error", error)
}

/// The folder at `path` was not written, for the reason `why`.
fn outside_run(path: &Path, why: String) -> Translatable {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_RUN)
        .arg("path", path.display().to_string())
        .arg("why", why)
}

/// Why the store did not do something.
fn failure_text(failure: &Failure) -> String {
    store_failure_text(
        failure,
        REACH,
        "the store could not do it, for a reason this version cannot name",
    )
}

/// The names of a place as a path.
fn relative<'n>(names: impl IntoIterator<Item = &'n [u8]>) -> PathBuf {
    names
        .into_iter()
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect()
}

/// A run's folders, for naming the places the store answers about.
#[derive(Clone, Copy)]
pub(super) struct Places<'a> {
    pub(super) layout: &'a Layout,
    pub(super) keys: &'a PackageKeys,
}

impl Places<'_> {
    /// The path of `key`, which lies below the project folder.
    fn path(&self, key: &StoreKey) -> PathBuf {
        let below = key.names().skip(self.keys.project.names().len());
        self.layout.project_dir.join(relative(below))
    }

    /// `key` below the written `folder`, `/`-separated; its own name when it
    /// lies beside it.
    pub(super) fn shown(key: &StoreKey, folder: &StoreKey) -> String {
        let above = match key.starts_with(folder) {
            true => folder.names().len(),
            false => key.names().len().saturating_sub(1),
        };
        let names: Vec<_> = key
            .names()
            .skip(above)
            .map(|name| String::from_utf8_lossy(name))
            .collect();
        names.join("/")
    }

    /// Why the package into `folder` stopped.
    pub(super) fn stopped(&self, stop: PackageStop, folder: &StoreKey) -> Translatable {
        match stop {
            PackageStop::OutsideProject(at) => {
                outside_project(&self.path(&at), &self.layout.project_dir)
            }
            PackageStop::OutsideRun { at, within } => {
                let within = self.path(&within);
                let why = format!(
                    "it leads outside {}, the folder this run writes",
                    within.display()
                );
                outside_run(&self.path(&at), why)
            }
            PackageStop::OwnedFolder(at) => Translatable::new(ids::OUTPUT_JOB_PACKAGE_OWNED_FOLDER)
                .arg("folder", self.path(&at).display().to_string()),
            PackageStop::IsAFolder(at) => is_a_folder(&self.path(&at)),
            PackageStop::KeptOnDisk { at, below } => {
                let real = relative(below.iter().map(Vec::as_slice));
                let real = self.layout.project_dir.join(real);
                Translatable::new(ids::OUTPUT_JOB_PACKAGE_KEPT_ON_DISK)
                    .arg("file", Self::shown(&at, folder))
                    .arg("real", real.display().to_string())
            }
            PackageStop::NoFreeFolder => Translatable::new(ids::OUTPUT_JOB_PACKAGE_RELEASE_FULL)
                .arg("count", MAX_SAME_DAY)
                .arg("name", self.layout.release.clone().unwrap_or_default()),
            PackageStop::ZipClash => Translatable::new(ids::OUTPUT_JOB_PACKAGE_ZIP_CLASH)
                .arg("file", zip_name(&self.layout.folder).unwrap_or_default()),
            PackageStop::ClearRefused { folder, why } => {
                Translatable::new(ids::OUTPUT_JOB_PACKAGE_CLEAR_REFUSED)
                    .arg("folder", self.path(&folder).display().to_string())
                    .arg("why", Translatable::new(clear_refusal(why)))
            }
            PackageStop::Failed { step, at, failure } => {
                self.failed(step, &self.path(&at), &failure)
            }
        }
    }

    /// The store could not do `step` at `path`.
    fn failed(&self, step: PackageStep, path: &Path, failure: &Failure) -> Translatable {
        let text = failure_text(failure);
        let id = match (step, failure) {
            (PackageStep::Reach, Failure::NotBound) => {
                return Translatable::new(ids::OUTPUT_JOB_PACKAGE_ROOT_NOT_BOUND)
                    .arg("path", self.layout.project_dir.display().to_string());
            }
            // Worded as the store's refusal, never as "not inside the
            // project": it says nothing of what is bound (Hakan 2026-12-20).
            (PackageStep::Reach, Failure::RefusedReference) => return outside_run(path, text),
            (PackageStep::Reach | PackageStep::Look, _) => ids::OUTPUT_JOB_PACKAGE_READ_FAILED,
            (PackageStep::MakeFolder, _) => ids::OUTPUT_JOB_PACKAGE_FOLDER_FAILED,
            (PackageStep::Write, _) => ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED,
            (PackageStep::List, _) => ids::OUTPUT_JOB_PACKAGE_LIST_FAILED,
        };
        io_failed(id, path, &text)
    }

    /// The file of an earlier run at `key` could not be deleted.
    pub(super) fn not_deleted(&self, key: &StoreKey, failure: &Failure) -> Translatable {
        io_failed(
            ids::OUTPUT_JOB_PACKAGE_DELETE_FAILED,
            &self.path(key),
            &failure_text(failure),
        )
    }
}

/// Why Clear may not run in a folder.
fn clear_refusal(why: ClearRefusal) -> MessageId {
    match why {
        ClearRefusal::ProjectFolder => ids::OUTPUT_JOB_PACKAGE_CLEAR_PROJECT_FOLDER,
        ClearRefusal::JobFolder => ids::OUTPUT_JOB_PACKAGE_CLEAR_JOB_FOLDER,
        ClearRefusal::OwnedFolder => ids::OUTPUT_JOB_PACKAGE_CLEAR_OWNED,
        ClearRefusal::Repository => ids::OUTPUT_JOB_PACKAGE_CLEAR_REPOSITORY,
    }
}
