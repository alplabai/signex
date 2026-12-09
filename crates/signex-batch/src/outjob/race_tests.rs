//! A file that appears after the planning checks and before its write is
//! refused, not replaced: `put` and `put_zip` write create-new, and a release
//! folder is created exclusively (#3695).

use std::cell::Cell;
use std::path::{Path, PathBuf};

use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::ModelsRead;
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

use super::*;
use crate::files::{FileError, LibrarySource, ProjectFiles};

/// When the other run acts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    /// As the first folder is made: after every planning check.
    FirstFolder,
    /// As the first file is written: after every check there is.
    FirstWrite,
}

/// The in-memory files, except that another run acts on them once, `at` a
/// moment of this one.
struct Racing<'a> {
    inner: &'a MemoryFiles,
    at: At,
    other: Box<dyn Fn(&MemoryFiles)>,
    raced: Cell<bool>,
}

impl Racing<'_> {
    fn race(&self, now: At) {
        if now == self.at && !self.raced.replace(true) {
            (self.other)(self.inner);
        }
    }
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

    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        self.race(At::FirstWrite);
        self.inner.write_new(path, bytes)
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
        self.race(At::FirstFolder);
        self.inner.create_folder(path)
    }

    fn create_new_folder(&self, path: &Path) -> Result<(), FileError> {
        self.inner.create_new_folder(path)
    }

    fn unix_seconds(&self) -> i64 {
        self.inner.unix_seconds()
    }
}

/// Another run's file lands on `plant` when the first folder is made.
fn racing<'a>(files: &'a MemoryFiles, plant: &str) -> Racing<'a> {
    let plant = PathBuf::from(plant);
    Racing {
        inner: files,
        at: At::FirstFolder,
        other: Box::new(move |files| {
            files
                .write_atomic(&plant, b"other run")
                .expect("the other run's file");
        }),
        raced: Cell::new(false),
    }
}

/// A second whole run of the same job happens at `at`, and succeeds.
fn racing_run(files: &MemoryFiles, at: At) -> Racing<'_> {
    Racing {
        inner: files,
        at,
        other: Box::new(|files| {
            let outcome = run_flat(files, None);
            assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
        }),
        raced: Cell::new(false),
    }
}

/// The netlist job with a release folder.
fn release_job() -> MemoryFiles {
    flat_with(&job_text(
        "",
        &[NET],
        Some((
            "\"Nets\"",
            "validate = false\nrelease_folder = true\nzip = true\n",
        )),
    ))
}

#[test]
fn of_two_writes_to_one_target_the_second_is_refused_and_the_first_survives() {
    let files = MemoryFiles::new();
    let path = Path::new("/work/p/out/a.zip");

    assert_eq!(files.write_new(path, b"first"), Ok(()));
    assert_eq!(
        files.write_new(path, b"second"),
        Err(FileError::AlreadyExists)
    );

    assert_eq!(files.get("/work/p/out/a.zip"), Some(b"first".to_vec()));
}

/// The other run writes the whole job between this run's last check and its
/// first write: only the create-new write can refuse it.
#[test]
fn of_two_runs_into_one_folder_the_second_to_write_is_refused() {
    let files = flat_with(&job_text("", &[NET], None));
    let port = racing_run(&files, At::FirstWrite);

    let outcome = run(&args("p/flat.snxprj", None), &port);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    let refusal = format!(
        "{} is already there; signex-batch replaces no file",
        shown("/work/p/out/flat.NET")
    );
    assert!(said.contains(&refusal), "{said}");
    assert!(!said.contains("cannot write"), "{said}");
    // Only the other run's write landed.
    assert_eq!(files.written(), [PathBuf::from("/work/p/out/flat.NET")]);
}

/// The other run takes the release folder's name after this run found it
/// free: this run takes the next name, zip included, and both finish.
#[test]
fn of_two_runs_into_one_release_folder_the_second_takes_the_next_name() {
    let files = release_job();
    let port = racing_run(&files, At::FirstFolder);

    let report = json(&run(&args("p/flat.snxprj", None), &port));

    assert_eq!(report["folder"], shown("/work/p/out/flat-1970-01-01-2"));
    assert_eq!(report["zip"], "flat-1970-01-01-2.zip");
    assert_eq!(
        files.written(),
        [
            "/work/p/out/flat-1970-01-01/flat.NET",
            "/work/p/out/flat-1970-01-01.zip",
            "/work/p/out/flat-1970-01-01-2/flat.NET",
            "/work/p/out/flat-1970-01-01-2.zip",
        ]
        .map(PathBuf::from)
    );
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
