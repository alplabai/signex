//! The batch's port filled from the real file-system adapter, as
//! `signex-batch`'s `main.rs` fills it (`DiskFiles`), with the clock pinned to
//! noon on [`super::DAY`]. A parity case run through it reads and writes a real
//! temporary folder, so the probes (links followed, is it there, is it a
//! folder, make a folder) are the adapter's, not a model of them.

use std::path::{Path, PathBuf};

use signex_batch::{FileError, LibrarySource, ProjectFiles};
use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::ModelsRead;
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

/// `main.rs`'s `DiskFiles`, but for the clock.
pub(super) struct DiskPort {
    pub(super) now: i64,
}

fn port_error(error: signex_io_fs::FsError) -> FileError {
    match error {
        signex_io_fs::FsError::NotFound(_) => FileError::NotFound,
        signex_io_fs::FsError::AlreadyExists(_) => FileError::AlreadyExists,
        signex_io_fs::FsError::TooLarge { max_bytes, .. } => FileError::TooLarge { max_bytes },
        other => FileError::Other(other.to_string()),
    }
}

impl LibrarySource for DiskPort {
    fn read_library(
        &self,
        path: &Path,
        symbols: &[(Uuid, Uuid)],
    ) -> Result<LibraryRows, FileError> {
        signex_io_fs::read_library(path, symbols).map_err(port_error)
    }

    fn read_footprint_models(
        &self,
        sources: &[FootprintSourceRef],
        libraries: &[PathBuf],
    ) -> ModelsRead {
        signex_io_fs::read_footprint_models(sources, libraries)
    }
}

impl ProjectFiles for DiskPort {
    fn absolute(&self, path: &Path) -> Result<PathBuf, FileError> {
        signex_io_fs::absolute(path).map_err(port_error)
    }

    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, FileError> {
        signex_io_fs::read_capped(path, max_bytes).map_err(port_error)
    }

    fn list(&self, dir: &Path) -> Result<Vec<PathBuf>, FileError> {
        signex_io_fs::list_dir(dir).map_err(port_error)
    }

    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        signex_io_fs::write_atomic(path, bytes).map_err(port_error)
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        signex_io_fs::write_new(path, bytes).map_err(port_error)
    }

    fn escapes_through_symlink(&self, root: &Path, path: &Path) -> bool {
        signex_io_fs::escapes_through_symlink(root, path)
    }

    fn resolve(&self, path: &Path) -> Option<PathBuf> {
        signex_io_fs::resolve(path)
    }

    fn has_entry(&self, path: &Path) -> bool {
        signex_io_fs::exists(path)
    }

    fn is_folder(&self, path: &Path) -> bool {
        signex_io_fs::is_folder(path)
    }

    fn create_folder(&self, path: &Path) -> Result<(), FileError> {
        signex_io_fs::create_folder(path).map_err(port_error)
    }

    fn create_new_folder(&self, path: &Path) -> Result<(), FileError> {
        signex_io_fs::create_new_folder(path).map_err(port_error)
    }

    fn unix_seconds(&self) -> i64 {
        self.now
    }
}
