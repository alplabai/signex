//! A file that appears after the planning checks and before its write is
//! refused, not replaced: `put` and `put_zip` look once more right before
//! they write.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::ModelsRead;
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

use super::*;
use crate::files::{FileError, LibrarySource, ProjectFiles};

/// The in-memory files, except that another run's file lands on `plant` when
/// the first folder is made: after every planning check, before any write.
struct Racing<'a> {
    inner: &'a MemoryFiles,
    plant: PathBuf,
    planted: Cell<bool>,
}

impl LibrarySource for Racing<'_> {
    fn read_library(
        &self,
        path: &Path,
        symbols: &[(Uuid, Uuid)],
    ) -> Result<LibraryRows, FileError> {
        self.inner.read_library(path, symbols)
    }

    fn read_footprint_models(
        &self,
        sources: &[FootprintSourceRef],
        libraries: &[PathBuf],
    ) -> ModelsRead {
        self.inner.read_footprint_models(sources, libraries)
    }
}

impl ProjectFiles for Racing<'_> {
    fn absolute(&self, path: &Path) -> Result<PathBuf, FileError> {
        self.inner.absolute(path)
    }

    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, FileError> {
        self.inner.read_capped(path, max_bytes)
    }

    fn list(&self, dir: &Path) -> Result<Vec<PathBuf>, FileError> {
        self.inner.list(dir)
    }

    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        self.inner.write_atomic(path, bytes)
    }

    fn escapes_through_symlink(&self, root: &Path, path: &Path) -> bool {
        self.inner.escapes_through_symlink(root, path)
    }

    fn resolve(&self, path: &Path) -> Option<PathBuf> {
        self.inner.resolve(path)
    }

    fn has_entry(&self, path: &Path) -> bool {
        self.inner.has_entry(path)
    }

    fn is_folder(&self, path: &Path) -> bool {
        self.inner.is_folder(path)
    }

    fn create_folder(&self, path: &Path) -> Result<(), FileError> {
        if !self.planted.replace(true) {
            self.inner.write_atomic(&self.plant, b"other run")?;
        }
        self.inner.create_folder(path)
    }

    fn unix_seconds(&self) -> i64 {
        self.inner.unix_seconds()
    }
}

fn racing<'a>(files: &'a MemoryFiles, plant: &str) -> Racing<'a> {
    Racing {
        inner: files,
        plant: PathBuf::from(plant),
        planted: Cell::new(false),
    }
}

#[test]
fn a_file_that_appears_before_its_write_is_not_replaced() {
    let files = flat_with(&job_text("", &[NET], None));
    let port = racing(&files, "/work/p/out/flat.NET");

    let outcome = run(&args("p/flat.snxprj", None), &port);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(said.contains("already there"), "{said}");
    assert!(said.contains(&shown("/work/p/out/flat.NET")), "{said}");
    assert_eq!(
        files.get("/work/p/out/flat.NET"),
        Some(b"other run".to_vec())
    );
    // The only write is the planted file itself.
    assert_eq!(files.written(), [PathBuf::from("/work/p/out/flat.NET")]);
}

#[test]
fn a_zip_that_appears_before_its_write_is_not_replaced() {
    let text = job_text(
        "",
        &[NET],
        Some((
            "\"Nets\"",
            "validate = false\nrelease_folder = true\nzip = true\n",
        )),
    );
    let files = flat_with(&text);
    let port = racing(&files, "/work/p/out/flat-1970-01-01.zip");

    let outcome = run(&args("p/flat.snxprj", None), &port);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(said.contains("already there"), "{said}");
    assert_eq!(
        files.get("/work/p/out/flat-1970-01-01.zip"),
        Some(b"other run".to_vec())
    );
}
