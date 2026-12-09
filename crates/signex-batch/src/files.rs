//! The file port: every file this crate reads or writes goes through
//! [`ProjectFiles`] (ADR-0006), so the library holds no file IO and a test
//! answers it from memory. `main.rs` is the only file that fills the port
//! from a real adapter.

use std::fmt;
use std::path::{Path, PathBuf};

use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::ModelsRead;
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

/// The largest file read: a project file or a sheet. The same 64 MiB bound
/// the app puts on a sheet (`MAX_SHEET_BYTES`) and on a project file
/// (`MAX_PROJECT_BYTES`); a real file is far smaller, so it only stops a
/// hostile or corrupt one.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Why a port operation failed. The caller names the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    /// Nothing is there.
    NotFound,
    /// Something is there, and the operation only makes what is new.
    AlreadyExists,
    /// The file holds more than the cap given.
    TooLarge { max_bytes: u64 },
    /// Any other refusal, as the adapter words it.
    Other(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "not found"),
            Self::AlreadyExists => write!(f, "already there"),
            Self::TooLarge { max_bytes } => write!(f, "larger than {max_bytes} bytes"),
            Self::Other(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for FileError {}

/// The libraries a batch run reads, read-only (#3639, #3663).
///
/// The BOM's price, lifecycle and library-name columns, and the 3D models a
/// DRC rule that measures part bodies reads, come from the libraries a
/// project declares. A host fills this from its library reader
/// (`signex_io_fs::read_library` and `read_footprint_models` in `main.rs`);
/// the library holds no library IO and a test answers it from memory. Nothing
/// here reaches a network: a library that lives on a library server is an
/// error or is passed over, and its parts stay blank or are measured by their
/// stored height.
pub trait LibrarySource {
    /// The rows, cached prices and symbol names of the library file at
    /// `path`. `symbols` are the `(library uuid, symbol uuid)` pairs whose
    /// names are wanted; pairs of other libraries are passed over.
    fn read_library(&self, path: &Path, symbols: &[(Uuid, Uuid)])
    -> Result<LibraryRows, FileError>;

    /// The 3D models of the library footprints `sources` from the library
    /// files `libraries`, each library found by its own id, as the app reads
    /// them for DRC (`signex_library::footprint_model`). A source whose
    /// library is not among them (a library-server one included) or whose
    /// model cannot be read is in `failures` with its reason.
    fn read_footprint_models(
        &self,
        sources: &[FootprintSourceRef],
        libraries: &[PathBuf],
    ) -> ModelsRead;
}

/// The files a batch run touches, and the libraries it reads.
pub trait ProjectFiles: LibrarySource {
    /// `path` against the working directory. The path need not exist.
    fn absolute(&self, path: &Path) -> Result<PathBuf, FileError>;

    /// The bytes of the regular file at `path`; a file over `max_bytes` is
    /// [`FileError::TooLarge`], never a prefix.
    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, FileError>;

    /// The entries of the folder `dir` as full paths, sorted.
    fn list(&self, dir: &Path) -> Result<Vec<PathBuf>, FileError>;

    /// Replace the file at `path` all at once: a reader sees the old file or
    /// the new one.
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError>;

    /// Write a new file at `path` all at once. Anything there (a link counts,
    /// even one to nothing) is [`FileError::AlreadyExists`] and stays as it
    /// is: of two writes to one path exactly one succeeds (#3695).
    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError>;

    /// Whether reaching `path` would leave the folder `root` through a
    /// symlink: the nearest existing ancestor of `path`, links resolved, is
    /// not inside `root`, links resolved. The GUI's check before it reads a
    /// project file.
    fn escapes_through_symlink(&self, root: &Path, path: &Path) -> bool;

    /// `path` with every link followed: its nearest part that is there
    /// resolved, the parts not made yet after it. `None` when that part does
    /// not resolve (a link to nothing) or a part after it is not a plain
    /// name. The probe of the Export Job's Package (`outjob`).
    fn resolve(&self, path: &Path) -> Option<PathBuf>;

    /// Whether anything is at `path`; a link counts, even one to nothing.
    /// (Not named `exists`: the IO census counts any `.exists()` call as a
    /// raw path probe, and this is the port, not the probe.)
    fn has_entry(&self, path: &Path) -> bool;

    /// Whether `path` is a folder, or a link to one.
    fn is_folder(&self, path: &Path) -> bool;

    /// Make the folder `path` and any above it that are missing.
    fn create_folder(&self, path: &Path) -> Result<(), FileError>;

    /// Make the folder `path`, whose parent is there. Anything already at
    /// `path` is [`FileError::AlreadyExists`]: of two callers exactly one
    /// makes it (#3695).
    fn create_new_folder(&self, path: &Path) -> Result<(), FileError>;

    /// Seconds since 1970-01-01 00:00:00 UTC: the date and time an export
    /// prints for `${CurrentDate}` and `${CurrentTime}`. A run pinned by
    /// `SOURCE_DATE_EPOCH` answers that value, so its files repeat.
    fn unix_seconds(&self) -> i64;
}
