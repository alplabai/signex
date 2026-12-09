//! `signex-batch`: thin entry over the library. The only file that touches the
//! process and the only one that names the file-system adapter (ADR-0006,
//! `scripts/io-census/adapter-users.txt`); the work is in `lib.rs`.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use signex_batch::{
    ExitStatus, FileError, LibrarySource, Outcome, ProjectFiles, USAGE, UsageError, parse_os, run,
};
use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::ModelsRead;
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

/// The port, filled from the file-system adapter.
struct DiskFiles;

impl LibrarySource for DiskFiles {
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

impl ProjectFiles for DiskFiles {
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
        signex_io_fs::unix_seconds()
    }
}

fn port_error(error: signex_io_fs::FsError) -> FileError {
    match error {
        signex_io_fs::FsError::NotFound(_) => FileError::NotFound,
        signex_io_fs::FsError::AlreadyExists(_) => FileError::AlreadyExists,
        signex_io_fs::FsError::TooLarge { max_bytes, .. } => FileError::TooLarge { max_bytes },
        other => FileError::Other(other.to_string()),
    }
}

fn main() -> ExitCode {
    // `args_os`: `args()` panics (exit 101) on an argument that is not
    // Unicode; `parse_os` turns it into a usage error.
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let status = match parse_os(&args) {
        Ok(command) => {
            // A malformed SOURCE_DATE_EPOCH falls back to the clock: say so.
            if let Some(warning) = signex_io_fs::epoch_warning() {
                eprintln!("{warning}");
            }
            finish(run(&command, &DiskFiles))
        }
        Err(UsageError::HelpRequested) => {
            print!("{USAGE}");
            ExitStatus::Clean
        }
        Err(UsageError::NoCommand) => {
            eprint!("{USAGE}");
            ExitStatus::Usage
        }
        Err(error) => {
            eprintln!("signex-batch: {error}");
            eprint!("{USAGE}");
            ExitStatus::Usage
        }
    };
    ExitCode::from(status.code())
}

/// Print what a run produced. A report that cannot be written to standard
/// output is a failed run, whatever the run found.
fn finish(outcome: Outcome) -> ExitStatus {
    for line in &outcome.stderr {
        eprintln!("{line}");
    }
    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(&outcome.stdout)
        .and_then(|()| stdout.flush())
    {
        Ok(()) => outcome.status,
        Err(error) => {
            eprintln!("signex-batch: cannot write the report to standard output: {error}");
            ExitStatus::Usage
        }
    }
}
