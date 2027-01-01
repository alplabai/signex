//! Test support shared by the subcommand tests: an in-memory
//! [`ProjectFiles`] and builders for project and sheet files.
//!
//! `#[cfg(test)] pub(crate)` rather than a public module: the `bom`, `pdf`
//! and `netlist` tests of this crate reuse it, and no other crate should
//! depend on a test double.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};
use signex_erc::{RuleKind, Severity};
use signex_library::bom_books::LibraryRows;
use signex_library::footprint_model::{FootprintModel, ModelsRead};
use signex_types::format::SnxSchematic;
use signex_types::part::FootprintSourceRef;
use signex_types::schematic::{Point, SchematicSheet, Symbol};
use uuid::Uuid;

use crate::files::{FileError, LibrarySource, ProjectFiles};

/// The working directory the in-memory files resolve relative paths against.
pub(crate) const CWD: &str = "/work";

/// `path` as a message prints it: lexically normalised as the loader does,
/// then shown with this platform's separators (`\work\p` on Windows).
pub(crate) fn shown(path: &str) -> String {
    signex_types::lexical_path::lexically_normalize(Path::new(path))
        .display()
        .to_string()
}

/// A file system in memory. A write lands in the map at once, as an atomic
/// write does, and is remembered in [`Self::written`].
#[derive(Default)]
pub(crate) struct MemoryFiles {
    files: RefCell<BTreeMap<PathBuf, Vec<u8>>>,
    written: RefCell<Vec<PathBuf>>,
    /// Every path a read was asked for, found or not.
    asked: RefCell<Vec<PathBuf>>,
    clock: i64,
    read_only: bool,
    /// Writes refused once this many have landed (a disk that fills up).
    fail_writes_after: Option<usize>,
    /// Folders that are links out of any project: a path at or below one
    /// escapes.
    escaping: Vec<PathBuf>,
    /// What the library port answers for a library file.
    libraries: BTreeMap<PathBuf, Result<LibraryRows, FileError>>,
    /// Every library file the run asked the port to read.
    asked_libraries: RefCell<Vec<PathBuf>>,
    /// What the model port answers: per library file, a footprint's model
    /// or why it cannot be read.
    models: Vec<(PathBuf, FootprintSourceRef, Result<FootprintModel, String>)>,
    /// The library files of each model read the run asked for.
    asked_models: RefCell<Vec<Vec<PathBuf>>>,
    /// Folders that are there with nothing in them (a folder with a file
    /// below it is there without being listed).
    folders: RefCell<BTreeSet<PathBuf>>,
    /// The folders the run made through the port, in order.
    made: RefCell<Vec<PathBuf>>,
    /// Every path the run asked the port to resolve, in order.
    resolved: RefCell<Vec<PathBuf>>,
    /// Links: a path at or below the first is the same place below the second.
    links: Vec<(PathBuf, PathBuf)>,
    /// Folders whose listing fails (a permission error).
    unlistable: Vec<PathBuf>,
}

impl MemoryFiles {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The library file at `path` reads as `rows`.
    pub(crate) fn with_library(mut self, path: &str, rows: LibraryRows) -> Self {
        self.libraries.insert(PathBuf::from(path), Ok(rows));
        self
    }

    /// The library file at `path` cannot be read: the port answers `error`.
    pub(crate) fn with_unreadable_library(mut self, path: &str, error: FileError) -> Self {
        self.libraries.insert(PathBuf::from(path), Err(error));
        self
    }

    /// The library files the run asked the port to read, in order.
    pub(crate) fn asked_libraries(&self) -> Vec<PathBuf> {
        self.asked_libraries.borrow().clone()
    }

    /// The library file at `library` holds the footprint `source`, whose 3D
    /// model reads as `model` (`Err`: why it cannot be read).
    pub(crate) fn with_model(
        mut self,
        library: &str,
        source: FootprintSourceRef,
        model: Result<FootprintModel, String>,
    ) -> Self {
        self.models.push((PathBuf::from(library), source, model));
        self
    }

    /// The library files of each model read the run asked for, in order.
    pub(crate) fn asked_models(&self) -> Vec<Vec<PathBuf>> {
        self.asked_models.borrow().clone()
    }

    /// Every write is refused, as a read-only target is.
    pub(crate) fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// The first `n` writes land and every one after them is refused, as on a
    /// disk that fills up: the `n + 1`th write fails.
    pub(crate) fn failing_write_after(mut self, n: usize) -> Self {
        self.fail_writes_after = Some(n);
        self
    }

    /// `folder` is a link out of the project: a path at or below it escapes.
    pub(crate) fn escaping(mut self, folder: &str) -> Self {
        self.escaping.push(PathBuf::from(folder));
        self
    }

    /// Listing `folder` fails, as a folder the user may not read does.
    pub(crate) fn unlistable(mut self, folder: &str) -> Self {
        self.unlistable.push(PathBuf::from(folder));
        self
    }

    /// An empty folder is there (a fixture, not a folder the run made).
    pub(crate) fn with_folder(self, path: &str) -> Self {
        self.folders.borrow_mut().insert(PathBuf::from(path));
        self
    }

    /// `from` is a link to `to`: the folder or file `from` names is `to`.
    pub(crate) fn linked(mut self, from: &str, to: &str) -> Self {
        self.links.push((PathBuf::from(from), PathBuf::from(to)));
        self
    }

    /// The folders the run made through the port, in order.
    pub(crate) fn folders_made(&self) -> Vec<PathBuf> {
        self.made.borrow().clone()
    }

    /// `path` with the links in it followed.
    fn followed(&self, path: &Path) -> PathBuf {
        let mut at = path.to_path_buf();
        // A link may lead to another; a loop ends after a few steps.
        for _ in 0..8 {
            let Some((from, to)) = self.links.iter().find(|(from, _)| at.starts_with(from)) else {
                break;
            };
            let rest = at
                .strip_prefix(from)
                .map(Path::to_path_buf)
                .unwrap_or_default();
            at = to.join(rest);
        }
        at
    }

    /// Whether any file or folder is strictly below `dir`.
    fn has_below(&self, dir: &Path) -> bool {
        let below = |path: &PathBuf| path != dir && path.starts_with(dir);
        self.files.borrow().keys().any(below) || self.folders.borrow().iter().any(below)
    }

    /// The clock reads `unix_seconds` (the default is the epoch).
    pub(crate) fn at(mut self, unix_seconds: i64) -> Self {
        self.clock = unix_seconds;
        self
    }

    /// Put a file there (a fixture, not a write of the run under test).
    pub(crate) fn with(self, path: &str, bytes: impl Into<Vec<u8>>) -> Self {
        self.files
            .borrow_mut()
            .insert(PathBuf::from(path), bytes.into());
        self
    }

    pub(crate) fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.files.borrow().get(Path::new(path)).cloned()
    }

    /// The paths the run wrote through the port, in order.
    pub(crate) fn written(&self) -> Vec<PathBuf> {
        self.written.borrow().clone()
    }

    /// The paths the run asked the port to read, in order.
    pub(crate) fn asked_to_read(&self) -> Vec<PathBuf> {
        self.asked.borrow().clone()
    }

    /// The paths the run asked the port to resolve, in order.
    pub(crate) fn asked_to_resolve(&self) -> Vec<PathBuf> {
        self.resolved.borrow().clone()
    }
}

impl LibrarySource for MemoryFiles {
    fn read_library(
        &self,
        path: &Path,
        _symbols: &[(Uuid, Uuid)],
    ) -> Result<LibraryRows, FileError> {
        self.asked_libraries.borrow_mut().push(path.to_path_buf());
        self.libraries
            .get(path)
            .cloned()
            .unwrap_or(Err(FileError::NotFound))
    }

    /// A source is read from the first of `libraries` that holds it; one
    /// none of them holds fails as the real reader words it.
    fn read_footprint_models(
        &self,
        sources: &[FootprintSourceRef],
        libraries: &[PathBuf],
    ) -> ModelsRead {
        self.asked_models.borrow_mut().push(libraries.to_vec());
        let mut read = ModelsRead::default();
        for source in sources {
            let held = self
                .models
                .iter()
                .find(|(file, held, _)| held == source && libraries.contains(file));
            let model = match held {
                Some((_, _, model)) => model.clone(),
                None => Err(format!("its library {} is not open", source.library)),
            };
            match model {
                Ok(model) => read.models.push((source.clone(), model)),
                Err(why) => read.failures.push((source.to_string(), why)),
            }
        }
        read
    }
}

impl ProjectFiles for MemoryFiles {
    fn absolute(&self, path: &Path) -> Result<PathBuf, FileError> {
        Ok(Path::new(CWD).join(path))
    }

    fn read_capped(&self, path: &Path, max_bytes: u64) -> Result<Vec<u8>, FileError> {
        self.asked.borrow_mut().push(path.to_path_buf());
        let files = self.files.borrow();
        let bytes = files.get(path).ok_or(FileError::NotFound)?;
        if bytes.len() as u64 > max_bytes {
            return Err(FileError::TooLarge { max_bytes });
        }
        Ok(bytes.clone())
    }

    /// The files and folders directly in `dir`; a folder made empty is there
    /// with nothing in it.
    fn list(&self, dir: &Path) -> Result<Vec<PathBuf>, FileError> {
        if self.unlistable.iter().any(|folder| folder == dir) {
            return Err(FileError::Other("permission denied".to_string()));
        }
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
        if self.read_only {
            return Err(FileError::Other("the target is read-only".to_string()));
        }
        if self
            .fail_writes_after
            .is_some_and(|n| self.written.borrow().len() >= n)
        {
            return Err(FileError::Other("no space left on the device".to_string()));
        }
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), bytes.to_vec());
        self.written.borrow_mut().push(path.to_path_buf());
        Ok(())
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> Result<(), FileError> {
        match self.has_entry(path) {
            true => Err(FileError::AlreadyExists),
            false => self.write_atomic(path, bytes),
        }
    }

    fn escapes_through_symlink(&self, _root: &Path, path: &Path) -> bool {
        self.escaping.iter().any(|folder| path.starts_with(folder))
    }

    fn resolve(&self, path: &Path) -> Option<PathBuf> {
        self.resolved.borrow_mut().push(path.to_path_buf());
        let plain = path
            .components()
            .all(|part| !matches!(part, Component::ParentDir | Component::CurDir));
        plain.then(|| self.followed(path))
    }

    fn has_entry(&self, path: &Path) -> bool {
        let at = self.followed(path);
        self.links.iter().any(|(from, _)| from == path)
            || self.files.borrow().contains_key(&at)
            || self.folders.borrow().contains(&at)
            || self.has_below(&at)
    }

    fn is_folder(&self, path: &Path) -> bool {
        let at = self.followed(path);
        self.folders.borrow().contains(&at) || self.has_below(&at)
    }

    fn create_folder(&self, path: &Path) -> Result<(), FileError> {
        if self.read_only {
            return Err(FileError::Other("the target is read-only".to_string()));
        }
        let at = self.followed(path);
        self.folders.borrow_mut().insert(at);
        self.made.borrow_mut().push(path.to_path_buf());
        Ok(())
    }

    fn create_new_folder(&self, path: &Path) -> Result<(), FileError> {
        match self.has_entry(path) {
            true => Err(FileError::AlreadyExists),
            false => self.create_folder(path),
        }
    }

    fn unix_seconds(&self) -> i64 {
        self.clock
    }
}

/// A sheet holding part `R1` with no value: the one finding every rule but
/// `PartWithoutValue` turned off leaves.
pub(crate) fn valueless_part() -> SchematicSheet {
    SchematicSheet {
        symbols: vec![Symbol {
            uuid: Uuid::from_u128(0x1304_5001),
            lib_id: "R".to_string(),
            reference: "R1".to_string(),
            position: Point::new(25.4, 25.4),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The sheet as a `.snxsch` file holds it.
pub(crate) fn sheet_file(sheet: &SchematicSheet) -> Vec<u8> {
    SnxSchematic::new(sheet.clone())
        .write_string()
        .expect("a fixture sheet encodes")
        .into_bytes()
}

/// The sheet read back from its file, as the run sees it.
pub(crate) fn reread(sheet: &SchematicSheet) -> SchematicSheet {
    let text = String::from_utf8(sheet_file(sheet)).expect("utf-8");
    SnxSchematic::parse(&text)
        .expect("a fixture sheet parses")
        .sheet
}

/// A `.snxprj` whose root is `root.snxsch`, listing `sheets` as its pages,
/// with `rules` as its `rules` section when given.
pub(crate) fn project_file(sheets: &[&str], rules: Option<Value>) -> Vec<u8> {
    project_file_rooted("root.snxsch", sheets, rules)
}

/// [`project_file`] with `root` as the declared `schematic_root`.
pub(crate) fn project_file_rooted(root: &str, sheets: &[&str], rules: Option<Value>) -> Vec<u8> {
    let pages: Vec<Value> = sheets
        .iter()
        .map(|name| json!({ "name": name, "filename": name }))
        .collect();
    let mut project = json!({
        "name": "p",
        "dir": "",
        "schematic_root": root,
        "pcb_file": null,
        "sheets": pages,
    });
    if let (Some(map), Some(rules)) = (project.as_object_mut(), rules) {
        map.insert("rules".to_string(), rules);
    }
    serde_json::to_vec(&project).expect("a fixture project encodes")
}

/// A `rules` section with every rule off but `PartWithoutValue`, which is
/// `severity`.
pub(crate) fn only_part_without_value(severity: Severity) -> Value {
    let mut severities: BTreeMap<&str, &str> = RuleKind::ALL
        .iter()
        .map(|rule| (rule.key(), Severity::Off.key()))
        .collect();
    severities.insert(RuleKind::PartWithoutValue.key(), severity.key());
    json!({ "erc": { "severity": severities } })
}

/// `/work/p/p.snxprj` over one valueless-part sheet, with `rules`.
pub(crate) fn one_part_project(rules: Option<Value>) -> MemoryFiles {
    MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], rules))
        .with("/work/p/root.snxsch", sheet_file(&valueless_part()))
}

/// `/work/p/p.snxprj` whose root sheet places a child file that is not on
/// disk: a project whose netlist has a hole.
pub(crate) fn missing_child_project() -> MemoryFiles {
    use signex_types::schematic::{ChildSheet, FillType};
    let child = ChildSheet {
        uuid: Uuid::from_u128(0x1304_6010),
        name: "gone".to_string(),
        filename: "gone.snxsch".to_string(),
        position: Point::new(0.0, 0.0),
        size: (10.0, 10.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let root = SchematicSheet {
        child_sheets: vec![child],
        ..valueless_part()
    };
    MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
        .with("/work/p/root.snxsch", sheet_file(&root))
}

/// The `flat` fixture (`tests/fixtures/README.md`) at `/work/p/`.
pub(crate) fn flat_fixture() -> MemoryFiles {
    MemoryFiles::new()
        .with(
            "/work/p/flat.snxprj",
            include_bytes!("../tests/fixtures/flat/flat.snxprj"),
        )
        .with(
            "/work/p/main.snxsch",
            include_bytes!("../tests/fixtures/flat/main.snxsch"),
        )
}

/// The `hier` fixture with its child file `stage.snxsch` gone: the top sheet
/// is printed, the two placements of the child are not (#4014).
pub(crate) fn hier_without_stage() -> MemoryFiles {
    MemoryFiles::new()
        .with(
            "/work/p/hier.snxprj",
            include_bytes!("../tests/fixtures/hier/hier.snxprj"),
        )
        .with(
            "/work/p/top.snxsch",
            include_bytes!("../tests/fixtures/hier/top.snxsch"),
        )
}

/// The `hier` fixture: one child file placed twice, at `/work/p/`.
pub(crate) fn hier_fixture() -> MemoryFiles {
    hier_without_stage().with(
        "/work/p/stage.snxsch",
        include_bytes!("../tests/fixtures/hier/stage.snxsch"),
    )
}

/// The `variant` fixture: variant `Lite` drops R2 and makes R1 47k.
pub(crate) fn variant_fixture() -> MemoryFiles {
    MemoryFiles::new()
        .with(
            "/work/p/variant.snxprj",
            include_bytes!("../tests/fixtures/variant/variant.snxprj"),
        )
        .with(
            "/work/p/main.snxsch",
            include_bytes!("../tests/fixtures/variant/main.snxsch"),
        )
}
