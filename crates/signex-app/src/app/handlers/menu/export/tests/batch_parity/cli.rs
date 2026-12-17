//! The CLI side of the parity tests: `signex_batch::run` over a project held
//! in memory, with the clock pinned.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use chrono::TimeZone;
use signex_batch::{
    BomArgs, BomFormat, Command, ExitStatus, FileError, LibrarySource, NetlistArgs, NetlistFormat,
    PdfArgs, ProjectFiles, run,
};
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::{LibraryRoot, ModelsRead, read_footprint_models};
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

use super::{DAY, Fixture};

/// The folder relative paths resolve against, as a shell's would.
const CWD: &str = "/work";

/// Noon UTC on [`DAY`], in Unix seconds: the instant the CLI side's clock is
/// pinned to.
pub(super) fn noon() -> i64 {
    let (year, month, day) = DAY;
    chrono::Utc
        .with_ymd_and_hms(year, month, day, 12, 0, 0)
        .single()
        .expect("noon is one instant")
        .timestamp()
}

/// A file system in memory: the fixture's files, what a run writes, and a
/// clock.
pub(super) struct MemFiles {
    files: RefCell<BTreeMap<PathBuf, Vec<u8>>>,
    now: i64,
    /// The fixture's folder on disk, where its libraries are read from.
    disk: PathBuf,
    /// Folders that are there with nothing in them.
    folders: RefCell<BTreeSet<PathBuf>>,
}

impl MemFiles {
    /// `fixture`'s files under [`Fixture::DIR`], the clock at noon UTC on
    /// [`DAY`]: the GUI side's `fixture_noon` prints the same date and the
    /// same `12:00` in any zone, and its library clock is this same instant.
    pub(super) fn of(fixture: Fixture) -> Self {
        let files = fixture
            .files()
            .into_iter()
            .map(|(name, bytes)| (Path::new(Fixture::DIR).join(name), bytes.to_vec()))
            .collect();
        Self {
            files: RefCell::new(files),
            now: noon(),
            disk: fixture.disk_dir(),
            folders: RefCell::new(BTreeSet::new()),
        }
    }

    fn get(&self, name: &str) -> Option<Vec<u8>> {
        self.files.borrow().get(&Path::new(CWD).join(name)).cloned()
    }

    /// Put a file there (a fixture, not a write of the run under test).
    pub(super) fn put(&self, path: &str, bytes: &[u8]) {
        self.files
            .borrow_mut()
            .insert(PathBuf::from(path), bytes.to_vec());
    }

    /// The bytes of the file at `path`, as a run wrote it.
    pub(super) fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.files.borrow().get(Path::new(path)).cloned()
    }

    /// Every file below `dir`, by its path below it with `/`.
    pub(super) fn tree(&self, dir: &str) -> BTreeMap<String, Vec<u8>> {
        self.files
            .borrow()
            .iter()
            .filter_map(|(path, bytes)| {
                let rest = path.strip_prefix(dir).ok()?;
                let names: Vec<String> = rest
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                (!names.is_empty()).then(|| (names.join("/"), bytes.clone()))
            })
            .collect()
    }

    /// Whether any file or folder is strictly below `dir`.
    fn has_below(&self, dir: &Path) -> bool {
        let below = |path: &PathBuf| path != dir && path.starts_with(dir);
        self.files.borrow().keys().any(below) || self.folders.borrow().iter().any(below)
    }
}

/// The libraries are the fixture's own files on disk, found under
/// [`Fixture::DIR`] as the project declares them, and read the way
/// `signex_io_fs::read_library` reads them: the read-only local adapter, then
/// `LibraryRows::read`.
impl LibrarySource for MemFiles {
    fn read_library(
        &self,
        path: &Path,
        symbols: &[(Uuid, Uuid)],
    ) -> Result<LibraryRows, FileError> {
        let inside = path
            .strip_prefix(Fixture::DIR)
            .map_err(|_| FileError::NotFound)?;
        let adapter = LocalGitAdapter::open_to_read(self.disk.join(inside))
            .map_err(|e| FileError::Other(e.to_string()))?;
        LibraryRows::read(&adapter, symbols.iter().copied())
            .map_err(|e| FileError::Other(e.to_string()))
    }

    /// Read from the fixture's library files on disk, as
    /// `signex_io_fs::read_footprint_models` reads them (#3663); a library
    /// outside [`Fixture::DIR`] is not there.
    fn read_footprint_models(
        &self,
        sources: &[FootprintSourceRef],
        libraries: &[PathBuf],
    ) -> ModelsRead {
        let roots: Vec<LibraryRoot> = libraries
            .iter()
            .filter_map(|path| path.strip_prefix(Fixture::DIR).ok())
            .map(|inside| LibraryRoot::at(self.disk.join(inside)))
            .collect();
        read_footprint_models(sources, &roots, None)
    }
}

impl ProjectFiles for MemFiles {
    fn absolute(&self, path: &Path) -> Result<PathBuf, FileError> {
        Ok(Path::new(CWD).join(path))
    }

    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, FileError> {
        let files = self.files.borrow();
        let bytes = files.get(path).ok_or(FileError::NotFound)?;
        if bytes.len() as u64 > max_bytes {
            return Err(FileError::TooLarge { max_bytes });
        }
        Ok(bytes.clone())
    }

    fn list(&self, dir: &Path) -> Result<Vec<PathBuf>, FileError> {
        let mut found: BTreeSet<PathBuf> = BTreeSet::new();
        let files = self.files.borrow();
        let folders = self.folders.borrow();
        for path in files.keys().chain(folders.iter()) {
            let Ok(rest) = path.strip_prefix(dir) else {
                continue;
            };
            if let Some(first) = rest.components().next() {
                found.insert(dir.join(first.as_os_str()));
            }
        }
        if found.is_empty() && !folders.contains(dir) {
            return Err(FileError::NotFound);
        }
        Ok(found.into_iter().collect())
    }

    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        match self.has_entry(path) {
            true => Err(FileError::AlreadyExists),
            false => self.write_atomic(path, bytes),
        }
    }

    fn unix_seconds(&self) -> i64 {
        self.now
    }

    /// The fixtures hold no links, so nothing leaves the project.
    fn escapes_through_symlink(&self, _root: &Path, _path: &Path) -> bool {
        false
    }

    fn resolve(&self, path: &Path) -> Option<PathBuf> {
        let plain = path
            .components()
            .all(|part| !matches!(part, Component::ParentDir | Component::CurDir));
        plain.then(|| path.to_path_buf())
    }

    fn has_entry(&self, path: &Path) -> bool {
        self.files.borrow().contains_key(path)
            || self.folders.borrow().contains(path)
            || self.has_below(path)
    }

    fn is_folder(&self, path: &Path) -> bool {
        self.folders.borrow().contains(path) || self.has_below(path)
    }

    fn create_folder(&self, path: &Path) -> Result<(), FileError> {
        self.folders.borrow_mut().insert(path.to_path_buf());
        Ok(())
    }

    fn create_new_folder(&self, path: &Path) -> Result<(), FileError> {
        match self.has_entry(path) {
            true => Err(FileError::AlreadyExists),
            false => self.create_folder(path),
        }
    }
}

/// Run `command` over a fresh copy of `fixture`, which must exit clean, and
/// return the file it wrote to `out`.
fn written(fixture: Fixture, command: Command, out: &str) -> Vec<u8> {
    let files = MemFiles::of(fixture);
    let outcome = run(&command, &files);
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    files.get(out).expect("the run wrote its file")
}

/// `bom --format <format> [--variant <variant>] --out <out>`.
pub(super) fn bom(
    fixture: Fixture,
    variant: Option<&str>,
    format: BomFormat,
    out: &str,
) -> Vec<u8> {
    let command = Command::Bom(BomArgs {
        project: fixture.project_path(),
        format,
        variant: variant.map(str::to_string),
        out: Some(PathBuf::from(out)),
    });
    written(fixture, command, out)
}

/// `pdf [--variant <variant>] --out out.pdf`.
pub(super) fn pdf(fixture: Fixture, variant: Option<&str>) -> Vec<u8> {
    let command = Command::Pdf(PdfArgs {
        project: fixture.project_path(),
        pages: None,
        variant: variant.map(str::to_string),
        out: Some(PathBuf::from("out.pdf")),
    });
    written(fixture, command, "out.pdf")
}

/// `netlist --format <format> --out <out>`.
pub(super) fn netlist(fixture: Fixture, format: NetlistFormat, out: &str) -> Vec<u8> {
    let command = Command::Netlist(NetlistArgs {
        project: fixture.project_path(),
        format,
        variant: None,
        out: Some(PathBuf::from(out)),
    });
    written(fixture, command, out)
}
