//! An export package written as one operation, and the deletion of the files
//! earlier runs wrote there (ADR-0006, port table: `ArtifactSink`;
//! write-ledger.md, "`ArtifactSink`: scope and timing"). Everything is
//! checked before the first file lands, the zip is given complete, and what
//! is deleted is a second operation under a permission of its own.

use std::collections::BTreeSet;

use crate::{Failure, StoreKey};

/// The files of one package, written into `folder` below the bound root
/// `project`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageWrite {
    /// The root the folder must lie under. It is only compared, never
    /// written.
    pub project: StoreKey,
    pub folder: StoreKey,
    /// Names of a new folder inside `folder` the files go in, tried in
    /// order: the first one where nothing is. Empty puts them in `folder`.
    pub release: Vec<String>,
    pub files: Vec<PackageFile>,
    pub zip: Option<PackageZip>,
    /// What to look for when the files are written, for a later
    /// [`ClearOutputs`].
    pub clear: Option<PackageClear>,
    /// Only check `folder` and its release names; write nothing.
    pub is_check_only: bool,
}

/// One file of a package, by its `/`-separated name below the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The package's finished zip, named after the folder it holds and written
/// after every file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageZip {
    pub bytes: Vec<u8>,
    /// Its key when it goes beside `folder`. Without it the zip goes inside
    /// `folder`: beside the release folder when there is one.
    pub beside: Option<StoreKey>,
}

/// The files of earlier runs the package looks for in its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageClear {
    /// The job file's own folder, where nothing may be cleared. It is only
    /// compared.
    pub job_folder: StoreKey,
    /// The files earlier runs wrote, in any folder, each by its real place
    /// (links followed).
    pub listed: BTreeSet<StoreKey>,
}

/// What a package write did. A package is not atomic: a stop names the files
/// that landed before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageWritten {
    /// The folder written, the release folder when there is one.
    pub folder: StoreKey,
    /// How many files landed, in the order given.
    pub landed: usize,
    pub is_zip_written: bool,
    /// The listed places below the real place of `folder`, a file there or
    /// not; none when the package looks for no earlier files.
    pub listed_below: BTreeSet<StoreKey>,
    /// The listed files that are there and that this package did not write.
    pub old: Vec<OldFile>,
    /// Why the package stopped; `None` when all of it was done.
    pub stop: Option<PackageStop>,
}

/// A file an earlier run wrote, as the package found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldFile {
    pub key: StoreKey,
    /// The file's identity on its volume, where a listing gives one.
    pub id: Option<u64>,
}

/// Why a package stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageStop {
    /// The folder at the key does not lie under the project's own root.
    OutsideProject(StoreKey),
    /// The place `at` leads, links followed, out of the run's folder `within`.
    OutsideRun { at: StoreKey, within: StoreKey },
    /// The folder holds the project's own files, such as `.git`.
    OwnedFolder(StoreKey),
    /// A folder is where a file goes.
    IsAFolder(StoreKey),
    /// The file at `at` is really one no run writes; `below` is its place
    /// below the project's root.
    KeptOnDisk { at: StoreKey, below: Vec<Vec<u8>> },
    /// Something is at every release name.
    NoFreeFolder,
    /// A file has the name of the zip, which goes in the same folder.
    ZipClash,
    /// Nothing may be cleared in the folder.
    ClearRefused { folder: StoreKey, why: ClearRefusal },
    /// The store could not do `step` at `at`.
    Failed {
        step: PackageStep,
        at: StoreKey,
        failure: Failure,
    },
}

/// Why nothing may be cleared in a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearRefusal {
    ProjectFolder,
    JobFolder,
    /// It lies in a folder of the project's own files.
    OwnedFolder,
    /// It holds a repository or a project file.
    Repository,
}

/// What a package was doing when the store failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageStep {
    /// Finding where the folder lies.
    Reach,
    /// Looking at a file's place.
    Look,
    MakeFolder,
    Write,
    /// Listing a folder for files of earlier runs.
    List,
}

/// The files of earlier runs to delete, in this order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClearOutputs {
    pub files: Vec<OldFile>,
}

/// The files deleted, and where the deleting stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputsCleared {
    pub removed: Vec<StoreKey>,
    pub stop: Option<NotCleared>,
}

/// The file at `at` could not be deleted; it and those after it stay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCleared {
    pub at: StoreKey,
    pub failure: Failure,
}

impl PackageWritten {
    /// Nothing written into `folder` yet.
    #[must_use]
    pub fn nothing(folder: StoreKey) -> Self {
        Self {
            folder,
            landed: 0,
            is_zip_written: false,
            listed_below: BTreeSet::new(),
            old: Vec::new(),
            stop: None,
        }
    }
}
