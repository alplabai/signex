//! Bulk library writer (#3110): build a whole library in memory, then write
//! its directory in one pass, with no git operations.
//!
//! Converters and importers collect part rows and primitives here and call
//! [`LibraryWriter::write`] once. The bytes come from the same serialisers
//! the adapter uses ([`LibraryFile::write`], `SymbolFile::to_toml_string`,
//! ...), so the output is canonical per `docs/LIBRARY_FORMAT.md` and writing
//! the same input twice gives the same bytes. [`LibraryWriter::write`]
//! creates a new library atomically; [`LibraryWriter::write_update`]
//! overwrites an earlier one per `docs/LIBRARY_CONVERTER_CONTRACT.md` §5.

mod dir_swap;
pub mod ledger;
mod render;
mod update;
mod update_guard;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::adapter::LibraryError;
use crate::alternate_supply::RowAlternateSupply;
use crate::component::ComponentRow;
use crate::library_file::{ColumnType, SnxlibManifest};
use crate::pricing::RowPricing;
use crate::primitive::{FootprintFile, SimFile, SymbolFile};

pub use ledger::LEDGER_FILE;
pub use update::{LedgerState, UpdateSummary};

/// Folder of the symbol envelopes, relative to the library root.
pub const SYMBOLS_DIR: &str = "symbols";
/// Folder of the footprint envelopes.
pub const FOOTPRINTS_DIR: &str = "footprints";
/// Folder of the simulation models.
pub const SIMS_DIR: &str = "sims";
/// Folder of the STEP models named by their SHA-256.
pub const STEP_DIR: &str = "step";

/// The folders a library keeps its documents in, relative to its root: the
/// folders beside a `.snxlib` that a library delete knows
/// (`LIBRARY_SUBFOLDERS` and `assets/datasheets/`) and the STEP folder.
pub const LIBRARY_KIND_DIRS: [&str; 7] = {
    let [classes, symbols, footprints, sims, models] =
        crate::adapters::local_git::LIBRARY_SUBFOLDERS;
    [
        classes,
        symbols,
        footprints,
        sims,
        models,
        crate::datasheet_asset::DATASHEET_ASSET_DIR,
        STEP_DIR,
    ]
};

/// The places of one library, named from its `.snxlib` path by
/// [`library_places`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryPlaces {
    /// The root when it is the library's own folder (`<Name>/` holding
    /// `<Name>.snxlib`): that folder itself is the library's, while other
    /// folders below it that are not kind folders are not.
    pub own_folder: Option<PathBuf>,
    /// Each kind folder under the root ([`LIBRARY_KIND_DIRS`]); every
    /// folder inside one is the library's.
    pub kind_folders: Vec<PathBuf>,
}

/// The places of the library whose `.snxlib` file is `file`, from the path
/// alone: the folder and file names are compared under `fold`, the
/// identity rule of the volume. `None` when `file` has no parent.
pub fn library_places(
    file: &Path,
    fold: signex_types::path_key::CaseFold,
) -> Option<LibraryPlaces> {
    let root = file.parent()?;
    let key =
        |name: &std::ffi::OsStr| signex_types::path_key::fold_name(&name.to_string_lossy(), fold);
    let is_own = match (root.file_name(), file.file_stem()) {
        (Some(name), Some(stem)) => key(name) == key(stem),
        _ => false,
    };
    Some(LibraryPlaces {
        own_folder: is_own.then(|| root.to_path_buf()),
        kind_folders: LIBRARY_KIND_DIRS
            .iter()
            .map(|kind| root.join(kind))
            .collect(),
    })
}

impl LibraryPlaces {
    /// Whether `folder` is one of these places: inside a kind folder, or the
    /// own folder itself, the paths compared as keys under `fold`
    /// (`path_key::fold_key`, component by component). Any other folder
    /// under the root, such as a project's `Outputs/` beside a project
    /// library, is not the library's.
    pub fn holds(&self, folder: &Path, fold: signex_types::path_key::CaseFold) -> bool {
        let key = |path: &Path| PathBuf::from(signex_types::path_key::fold_key(path, fold));
        let folder = key(folder);
        let inside_kind = (self.kind_folders.iter()).any(|kind| folder.starts_with(key(kind)));
        let is_own = (self.own_folder.as_deref()).is_some_and(|own| folder == key(own));
        inside_kind || is_own
    }
}

/// Whether `folder` is a place of the library whose `.snxlib` file is
/// `file` ([`library_places`], [`LibraryPlaces::holds`]). A root named as
/// the library's that is one of `others` (folders the caller knows belong
/// to something else, such as a project's folder) is not its own folder;
/// its kind folders stay its places. Path only, never the disk.
pub fn is_library_place(
    file: &Path,
    folder: &Path,
    others: &[&Path],
    fold: signex_types::path_key::CaseFold,
) -> bool {
    let Some(mut places) = library_places(file, fold) else {
        return false;
    };
    let key = |path: &Path| PathBuf::from(signex_types::path_key::fold_key(path, fold));
    let taken = |own: &Path| others.iter().any(|other| key(other) == key(own));
    if places.own_folder.as_deref().is_some_and(taken) {
        places.own_folder = None;
    }
    places.holds(folder, fold)
}

/// One part table as the writer holds it.
#[derive(Debug, Clone, Default)]
pub struct TableDraft {
    /// The rows, in any order: the `.snxlib` writer sorts them by `row_id`.
    pub rows: Vec<ComponentRow>,
    /// `[tables.<name>.column_types]`.
    pub column_types: BTreeMap<String, ColumnType>,
    /// `[tables.<name>.pricing...]`, keyed by `row_id`. Normally empty.
    pub pricing: BTreeMap<String, RowPricing>,
    /// `[tables.<name>.alternate_supply...]` (#3046), keyed by `row_id`.
    /// Normally empty.
    pub alternate_supply: BTreeMap<String, RowAlternateSupply>,
}

/// A library being assembled in memory. See the module docs.
#[derive(Debug, Clone)]
pub struct LibraryWriter {
    file_stem: String,
    manifest: SnxlibManifest,
    tables: BTreeMap<String, TableDraft>,
    /// Envelope file name (`<name>.snxsym`) -> envelope.
    symbol_files: BTreeMap<String, SymbolFile>,
    /// Footprint uuid -> its one-footprint envelope.
    footprints: BTreeMap<Uuid, FootprintFile>,
    /// Model uuid -> its one-model envelope.
    sims: BTreeMap<Uuid, SimFile>,
    /// Lower-case hex SHA-256 -> raw STEP bytes.
    step_models: BTreeMap<String, Vec<u8>>,
    /// The `updated` time [`Self::write_update`] gives a changed row.
    update_time: Option<DateTime<Utc>>,
}

impl LibraryWriter {
    /// A library written as `<dir>/<file_stem>.snxlib` with `manifest`.
    pub fn new(file_stem: impl Into<String>, manifest: SnxlibManifest) -> Self {
        Self {
            file_stem: file_stem.into(),
            manifest,
            tables: BTreeMap::new(),
            symbol_files: BTreeMap::new(),
            footprints: BTreeMap::new(),
            sims: BTreeMap::new(),
            step_models: BTreeMap::new(),
            update_time: None,
        }
    }

    pub fn manifest(&self) -> &SnxlibManifest {
        &self.manifest
    }

    pub fn manifest_mut(&mut self) -> &mut SnxlibManifest {
        &mut self.manifest
    }

    /// The table `name`, created empty on first use.
    pub fn table_mut(&mut self, name: &str) -> &mut TableDraft {
        self.tables.entry(name.to_string()).or_default()
    }

    /// Add `row` to table `table`. Its `content_hash` is recomputed on write.
    pub fn add_row(&mut self, table: &str, row: ComponentRow) {
        self.table_mut(table).rows.push(row);
    }

    /// Add a symbol envelope and return its file name under `symbols/`:
    /// the slug of its display name (or first symbol's name), or
    /// `<file_uuid>.snxsym` when that name is taken, as the editor names a
    /// new envelope.
    pub fn add_symbol_file(&mut self, file: SymbolFile) -> String {
        let label = if file.display_name.trim().is_empty() {
            file.symbols.first().map(|s| s.name.as_str()).unwrap_or("")
        } else {
            file.display_name.as_str()
        };
        let mut name = format!("{}.snxsym", crate::adapters::local_git::slugify(label));
        if self.symbol_files.contains_key(&name) {
            name = format!("{}.snxsym", file.file_uuid);
        }
        self.symbol_files.insert(name.clone(), file);
        name
    }

    /// Add a footprint envelope. It must hold exactly one footprint, which
    /// names the file (`footprints/<uuid>.snxfpt`); see the format's open
    /// point 1.
    pub fn add_footprint_file(&mut self, file: FootprintFile) -> Result<(), LibraryError> {
        let [fp] = file.footprints.as_slice() else {
            return Err(LibraryError::InvalidData(format!(
                "footprint envelope {} holds {} footprints; a library footprint file holds exactly one",
                file.file_uuid,
                file.footprints.len()
            )));
        };
        let uuid = fp.uuid;
        if self.footprints.insert(uuid, file).is_some() {
            return Err(LibraryError::Conflict(format!(
                "footprint {uuid} added twice"
            )));
        }
        Ok(())
    }

    /// Add a simulation envelope holding exactly one model.
    pub fn add_sim_file(&mut self, file: SimFile) -> Result<(), LibraryError> {
        let [model] = file.models.as_slice() else {
            return Err(LibraryError::InvalidData(format!(
                "sim envelope {} holds {} models; a library sim file holds exactly one",
                file.file_uuid,
                file.models.len()
            )));
        };
        let uuid = model.uuid;
        if self.sims.insert(uuid, file).is_some() {
            return Err(LibraryError::Conflict(format!(
                "sim model {uuid} added twice"
            )));
        }
        Ok(())
    }

    /// Store STEP bytes as `step/<sha256>.step` and return the hash, the
    /// value a footprint's `step_attachment.content_hash` takes.
    pub fn add_step_model(&mut self, bytes: Vec<u8>) -> String {
        let hash = crate::datasheet_asset::datasheet_hash(&bytes);
        self.step_models.insert(hash.clone(), bytes);
        hash
    }

    /// Pin the `updated` time [`Self::write_update`] stamps on a changed
    /// row; the current time when unset.
    pub fn set_update_time(&mut self, at: DateTime<Utc>) {
        self.update_time = Some(at);
    }

    /// Every file of the library, path relative to the root -> bytes.
    pub fn render(&self) -> Result<BTreeMap<PathBuf, Vec<u8>>, LibraryError> {
        render::render(self)
    }

    /// Write the library into `dir`, which must not exist or be an empty
    /// folder, with the writer's ledger of what it wrote ([`LEDGER_FILE`]). The files are written into a temporary sibling folder that is
    /// then renamed to `dir`, so `dir` either holds the whole library or is
    /// left as it was. Returns the path of the `.snxlib`.
    pub fn write(&self, dir: &Path) -> Result<PathBuf, LibraryError> {
        let mut files = self.render()?;
        let ledger = self.ledger(&files);
        files.insert(PathBuf::from(LEDGER_FILE), ledger.to_bytes());
        dir_swap::write_whole(dir, &files)?;
        Ok(dir.join(self.snxlib_file_name()))
    }

    /// Overwrite the library this writer's converter wrote into `dir` before
    /// (contract §5). What the previous write recorded in its ledger is
    /// replaced, or deleted when the writer no longer has it; rows and files
    /// a user added survive. Nothing is committed: run it only on a library
    /// whose changes are committed (the app checks, #3114). See [`update`]
    /// for what is kept, and for the error a failure part way returns.
    pub fn write_update(&self, dir: &Path) -> Result<UpdateSummary, LibraryError> {
        update::write_update(self, dir)
    }

    /// The ledger of a write that produced `files`: every row and every
    /// primitive file, not the STEP files (never deleted).
    fn ledger(&self, files: &BTreeMap<PathBuf, Vec<u8>>) -> ledger::Ledger {
        let mut out = ledger::Ledger::new(self.manifest.library_id);
        out.rows = self
            .tables
            .values()
            .flat_map(|t| &t.rows)
            .map(|r| r.row_id)
            .collect();
        out.files = files
            .keys()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .filter(|rel| ledger::is_writer_file_name(rel))
            .collect();
        out
    }

    fn snxlib_file_name(&self) -> String {
        format!("{}.snxlib", self.file_stem)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use signex_types::path_key::CaseFold;

    use super::{LibraryPlaces, library_places};

    fn kinds(root: &Path) -> Vec<PathBuf> {
        [
            "classes",
            "symbols",
            "footprints",
            "sims",
            "3dmodels",
            "assets/datasheets",
            "step",
        ]
        .iter()
        .map(|kind| root.join(kind))
        .collect()
    }

    /// `<Name>/<Name>.snxlib`: the root is the library's own folder, and
    /// each kind folder is named below it.
    #[test]
    fn a_library_in_its_own_folder_names_that_folder_and_each_kind_folder() {
        let root = Path::new("/w/Parts");
        let places = library_places(&root.join("Parts.snxlib"), CaseFold::PRESERVE);
        assert_eq!(
            places,
            Some(LibraryPlaces {
                own_folder: Some(root.to_path_buf()),
                kind_folders: kinds(root),
            })
        );
    }

    /// A `.snxlib` beside other files (a project library): only its kind
    /// folders are its places.
    #[test]
    fn a_library_beside_other_files_names_only_its_kind_folders() {
        let root = Path::new("/w/Project");
        let places = library_places(&root.join("Lib.snxlib"), CaseFold::PRESERVE)
            .expect("the file has a folder");
        assert_eq!(places.own_folder, None);
        assert_eq!(places.kind_folders, kinds(root));
    }

    /// The folder and file names are compared by the volume's identity
    /// rule: one case apart they are one name where case folds only.
    #[test]
    fn the_own_folder_test_follows_the_case_rule() {
        let file = Path::new("/w/parts/PARTS.snxlib");
        let folded = library_places(file, CaseFold::case_only()).expect("a folder");
        assert_eq!(folded.own_folder, Some(PathBuf::from("/w/parts")));
        let kept = library_places(file, CaseFold::PRESERVE).expect("a folder");
        assert_eq!(kept.own_folder, None);
    }

    /// A folder inside a kind folder, or the own folder itself, is a place;
    /// another folder under the root, or one beside it, is not.
    #[test]
    fn a_place_is_inside_a_kind_folder_or_the_own_folder_itself() {
        let file = Path::new("/w/Parts/Parts.snxlib");
        let place = |folder: &str| {
            super::is_library_place(file, Path::new(folder), &[], CaseFold::PRESERVE)
        };
        assert!(place("/w/Parts"));
        assert!(place("/w/Parts/footprints"));
        assert!(place("/w/Parts/footprints/gerbers"));
        assert!(place("/w/Parts/assets/datasheets/x"));
        assert!(place("/w/Parts/classes"));
        assert!(place("/w/Parts/3dmodels/x"));
        assert!(!place("/w/Parts/Outputs"));
        assert!(!place("/w/Parts/assets"));
        assert!(!place("/w"));
        assert!(!place("/w/Parts2"));
        let project = Path::new("/w/P/Lib.snxlib");
        assert!(!super::is_library_place(
            project,
            Path::new("/w/P"),
            &[],
            CaseFold::PRESERVE
        ));
        assert!(super::is_library_place(
            project,
            Path::new("/w/P/SYMBOLS/a"),
            &[],
            CaseFold::case_only()
        ));
    }

    /// A root named as the library's that is one of `others` (a project's
    /// folder) is not its own folder; its kind folders stay its places.
    #[test]
    fn an_own_folder_that_belongs_to_another_is_not_a_place() {
        let file = Path::new("/w/Parts/Parts.snxlib");
        let others = [Path::new("/w/parts")];
        let place = |folder: &str, fold| {
            super::is_library_place(file, Path::new(folder), &others, fold)
        };
        assert!(!place("/w/Parts", CaseFold::case_only()));
        assert!(place("/w/Parts/symbols", CaseFold::case_only()));
        assert!(place("/w/Parts", CaseFold::PRESERVE));
    }

    /// A path with no parent names no places.
    #[test]
    fn a_path_without_a_folder_names_no_places() {
        assert_eq!(library_places(Path::new("/"), CaseFold::PRESERVE), None);
    }
}
