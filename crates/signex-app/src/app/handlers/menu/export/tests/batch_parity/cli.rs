//! The CLI side of the parity tests: `signex_batch::run` over a project held
//! in memory, with the clock pinned.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::TimeZone;
use signex_batch::{
    BomArgs, BomFormat, Command, ExitStatus, FileError, LibrarySource, NetlistArgs, NetlistFormat,
    PdfArgs, ProjectFiles, run,
};
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::bom_books::LibraryRows;
use uuid::Uuid;

use super::{DAY, Fixture};

/// The folder relative paths resolve against, as a shell's would.
const CWD: &str = "/work";

/// A file system in memory: the fixture's files, what a run writes, and a
/// clock.
pub(super) struct MemFiles {
    files: RefCell<BTreeMap<PathBuf, Vec<u8>>>,
    now: i64,
    /// The fixture's folder on disk, where its libraries are read from.
    disk: PathBuf,
}

impl MemFiles {
    /// `fixture`'s files under [`Fixture::DIR`], the clock at noon UTC on
    /// [`DAY`]: the GUI side's `fixture_noon` prints the same date and the
    /// same `12:00` in any zone.
    pub(super) fn of(fixture: Fixture) -> Self {
        let files = fixture
            .files()
            .into_iter()
            .map(|(name, bytes)| (Path::new(Fixture::DIR).join(name), bytes.to_vec()))
            .collect();
        let (year, month, day) = DAY;
        let noon = chrono::Utc
            .with_ymd_and_hms(year, month, day, 12, 0, 0)
            .single()
            .expect("noon is one instant");
        Self {
            files: RefCell::new(files),
            now: noon.timestamp(),
            disk: fixture.disk_dir(),
        }
    }

    fn get(&self, name: &str) -> Option<Vec<u8>> {
        self.files.borrow().get(&Path::new(CWD).join(name)).cloned()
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
        let found: Vec<PathBuf> = (self.files.borrow().keys())
            .filter(|path| path.parent() == Some(dir))
            .cloned()
            .collect();
        if found.is_empty() {
            return Err(FileError::NotFound);
        }
        Ok(found)
    }

    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }

    fn unix_seconds(&self) -> i64 {
        self.now
    }

    /// The fixtures hold no links, so nothing leaves the project.
    fn escapes_through_symlink(&self, _root: &Path, _path: &Path) -> bool {
        false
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
