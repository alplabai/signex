//! A new part in one write (#4126): a symbol file, a footprint file and the
//! row that binds both, committed together. The files are written under the
//! library's write lock, inside the row write, and the row write's one
//! commit takes them with the `.snxlib`. A refusal or a failure at any step
//! before the `.snxlib` lands removes every file and folder this write made,
//! under the lock when the step is the write's own, so no half part stays
//! behind. Rules: `docs/EXTENSION_API.md`, "Adding a part to a library".

use super::*;
use crate::io_ports::{LocalNewFile, LocalPartFiles, NewFile, PartFiles};
use crate::primitive::FootprintFile;
use crate::primitive::PrimitiveRef;

/// Where a new part's two files go in a library folder: one file per
/// primitive, named by its uuid, as every footprint is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPartFiles {
    /// The `.snxsym` file of the part's symbol.
    pub symbol: PathBuf,
    /// The `.snxfpt` file of the part's footprint.
    pub footprint: PathBuf,
}

impl NewPartFiles {
    /// The files of a part whose symbol is `symbol` and footprint
    /// `footprint`, in the library folder `root_dir`.
    pub fn in_library(root_dir: &Path, symbol: Uuid, footprint: Uuid) -> Self {
        Self {
            symbol: root_dir.join(rel_path(PrimitiveKind::Symbol, symbol)),
            footprint: root_dir.join(rel_path(PrimitiveKind::Footprint, footprint)),
        }
    }
}

/// The library-relative path of the primitive file of `kind` for `uuid`.
fn rel_path(kind: PrimitiveKind, uuid: Uuid) -> String {
    format!("{}/{uuid}.{}", primitive_subdir(kind), primitive_ext(kind))
}

/// The steps of the write a test can make fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FailAt {
    /// After the symbol file is written.
    Symbol,
    /// After both files are written, before the `.snxlib`.
    Footprint,
}

#[cfg(test)]
thread_local! {
    /// The step the next part write on this thread fails after.
    pub(super) static FAIL_AT: std::cell::Cell<Option<FailAt>> = const { std::cell::Cell::new(None) };
}

/// A test's failure after `step`; never outside tests.
#[cfg(test)]
fn fail_at(step: FailAt) -> Result<(), LibraryError> {
    if FAIL_AT.with(|cell| cell.get()) == Some(step) {
        return Err(LibraryError::Backend(format!(
            "test failure after {step:?}"
        )));
    }
    Ok(())
}

#[cfg(not(test))]
fn fail_at(_step: FailAt) -> Result<(), LibraryError> {
    Ok(())
}

/// The one symbol of `symbol` and the one footprint of `footprint`, or why
/// the two files are not one new part: each holds exactly one.
pub fn part_primitives<'a>(
    symbol: &'a SymbolFile,
    footprint: &'a FootprintFile,
) -> Result<(&'a Symbol, &'a Footprint), LibraryError> {
    let symbol = match symbol.symbols.as_slice() {
        [symbol] => symbol,
        other => {
            return Err(LibraryError::InvalidData(format!(
                "a new part's symbol file holds one symbol; this one holds {}",
                other.len()
            )));
        }
    };
    match footprint.footprints.as_slice() {
        [footprint] => Ok((symbol, footprint)),
        other => Err(LibraryError::InvalidData(format!(
            "a new part's footprint file holds one footprint; this one holds {}",
            other.len()
        ))),
    }
}

/// The encoded files of one part, checked against the row that binds them.
struct PartBytes {
    files: NewPartFiles,
    rels: Vec<String>,
    symbol: Vec<u8>,
    footprint: Vec<u8>,
}

impl LocalGitAdapter {
    /// [`Self::insert_part_committed`], the files alone, for the tests.
    #[cfg(test)]
    pub(super) fn insert_part_files(
        &self,
        table: &str,
        row: ComponentRow,
        symbol: &SymbolFile,
        footprint: &FootprintFile,
        msg: &str,
    ) -> Result<NewPartFiles, LibraryError> {
        (self.insert_part_committed(table, row, symbol, footprint, msg)).map(|(files, _)| files)
    }

    /// [`LibraryAdapter::insert_part`] for a local library: the files
    /// written and what the write's one commit did (#4193). A failed commit
    /// is a landed part, never an error.
    pub(super) fn insert_part_committed(
        &self,
        table: &str,
        row: ComponentRow,
        symbol: &SymbolFile,
        footprint: &FootprintFile,
        msg: &str,
    ) -> Result<(NewPartFiles, CommitOutcome), LibraryError> {
        let bytes = self.part_bytes(&row, symbol, footprint)?;
        // Checked before any byte is written; checked again under the lock.
        let lib_row = component_to_library_row(&row)?;
        let disk: &dyn PartFiles = &LocalPartFiles;
        if !disk.holds_folder(&self.root_dir) {
            return Err(LibraryError::Backend(format!(
                "{}: the library folder is missing",
                self.root_dir.display()
            )));
        }
        let mut made: Vec<PathBuf> = Vec::new();
        let committed = match self.write_part(table, &row, lib_row, &bytes, &mut made, msg) {
            Ok(committed) => committed,
            Err(error) => return Err(remove_made(disk, made, error)),
        };
        self.symbol_index.record(symbol, &bytes.files.symbol);
        Ok((bytes.files, committed))
    }

    /// Encode the two files, refusing what is not one part bound by `row`.
    fn part_bytes(
        &self,
        row: &ComponentRow,
        symbol: &SymbolFile,
        footprint: &FootprintFile,
    ) -> Result<PartBytes, LibraryError> {
        let (sym, fp) = part_primitives(symbol, footprint)?;
        let library = self.library_id();
        if row.symbol_ref != PrimitiveRef::new(library, sym.uuid)
            || row.footprint_ref != Some(PrimitiveRef::new(library, fp.uuid))
        {
            return Err(LibraryError::InvalidData(
                "the new row must bind the part's own symbol and footprint in this library".into(),
            ));
        }
        let symbol_text = symbol
            .to_toml_string()
            .map_err(|e| LibraryError::Backend(format!("emit .snxsym: {e}")))?;
        let footprint_text = footprint
            .to_toml_string()
            .map_err(|e| LibraryError::Backend(format!("emit .snxfpt: {e}")))?;
        Ok(PartBytes {
            files: NewPartFiles::in_library(&self.root_dir, sym.uuid, fp.uuid),
            rels: vec![
                rel_path(PrimitiveKind::Symbol, sym.uuid),
                rel_path(PrimitiveKind::Footprint, fp.uuid),
            ],
            symbol: symbol_text.into_bytes(),
            footprint: footprint_text.into_bytes(),
        })
    }

    /// The row write that carries the two files. A refusal or failure while
    /// staging takes back what it made before the write lock is let go;
    /// what a later step of the row write made stays on `made`, so the
    /// caller can take it back.
    fn write_part(
        &self,
        table: &str,
        row: &ComponentRow,
        lib_row: LibraryRow,
        bytes: &PartBytes,
        made: &mut Vec<PathBuf>,
        msg: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        let new_pn = row.internal_pn.to_string();
        let fallback = format!("new part {new_pn} into {table}");
        let disk: &dyn PartFiles = &LocalPartFiles;
        self.save_row_edit_committed(
            table,
            |lf| match self.stage_part(lf, table, row, lib_row, bytes, made) {
                Ok(change) => Ok(change),
                Err(error) => Err(remove_made(disk, std::mem::take(made), error)),
            },
            &bytes.rels,
            msg,
            &fallback,
        )
    }

    /// Check the part against `lf`, write its two files and add its row to
    /// `table`; every file and folder written is pushed to `made`.
    fn stage_part(
        &self,
        lf: &mut LibraryFile,
        table: &str,
        row: &ComponentRow,
        lib_row: LibraryRow,
        bytes: &PartBytes,
        made: &mut Vec<PathBuf>,
    ) -> Result<RowChange, LibraryError> {
        check_insert_unique(lf, &row.row_id.to_string(), row.internal_pn.as_str())?;
        let entry = (lf.tables.get_mut(table))
            .ok_or_else(|| LibraryError::NotFound(format!("table {table} not in library")))?;
        validate_legacy_header(table, &entry.columns)?;
        self.refuse_taken_symbol(row.symbol_ref.uuid)?;
        self.write_new_file(&bytes.files.symbol, &bytes.symbol, made)?;
        fail_at(FailAt::Symbol)?;
        self.write_new_file(&bytes.files.footprint, &bytes.footprint, made)?;
        fail_at(FailAt::Footprint)?;
        declare_alternate_symbols_column(&mut entry.columns, &lib_row);
        entry.rows.push(Arc::new(lib_row));
        Ok(RowChange::Wrote(entry.rows.len() - 1))
    }

    /// Refuse a symbol uuid some file of this library already holds, or a
    /// skipped file may hold, as a symbol save does.
    fn refuse_taken_symbol(&self, uuid: Uuid) -> Result<(), LibraryError> {
        match self.locate_symbol_file(uuid)? {
            Some((path, _)) => Err(LibraryError::Conflict(format!(
                "{}: the library already has symbol {uuid}",
                path.display()
            ))),
            None => self.refuse_if_skipped_file_mentions(uuid),
        }
    }

    /// Write `bytes` at `path`, which must not exist, making its folder if
    /// it is missing; what was made goes on `made`.
    fn write_new_file(
        &self,
        path: &Path,
        bytes: &[u8],
        made: &mut Vec<PathBuf>,
    ) -> Result<(), LibraryError> {
        let dir = path
            .parent()
            .ok_or_else(|| LibraryError::Backend(format!("{}: no folder", path.display())))?;
        let disk: &dyn PartFiles = &LocalPartFiles;
        if disk.make_missing_folder(dir)? {
            made.push(dir.to_path_buf());
        }
        disk.confine(&self.root_dir, path)?;
        let new_file: &dyn NewFile = &LocalNewFile;
        match new_file.write_new(path, bytes) {
            Ok(()) => {
                made.push(path.to_path_buf());
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(LibraryError::Conflict(
                format!("{}: a file is already there", path.display()),
            )),
            Err(e) => Err(LibraryError::Io(e)),
        }
    }
}

/// Take back what a failed part write made, newest first; `error` with a
/// note of anything that could not be removed.
fn remove_made(disk: &dyn PartFiles, made: Vec<PathBuf>, error: LibraryError) -> LibraryError {
    let mut left: Vec<String> = Vec::new();
    for path in made.iter().rev() {
        if disk.take_back(path).is_err() {
            left.push(path.display().to_string());
        }
    }
    if left.is_empty() {
        return error;
    }
    LibraryError::Backend(format!(
        "{error}; these files of the unfinished part could not be removed: {}",
        left.join(", ")
    ))
}
