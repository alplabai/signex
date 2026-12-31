//! The BOM's price, lifecycle and library-name columns (#3639), from the
//! libraries the project itself declares.
//!
//! The GUI fills these from the libraries it has open; this fills them from
//! the project's `libraries` list, read through the [`LibrarySource`] port, and
//! builds the books with the same code (`signex_library::bom_books`,
//! `signex_output::BomOptions::library_names`). So for a project whose declared
//! libraries are the ones open in the app, the cells are the same.
//!
//! Prices are the ones the library files already cache: the run never asks a
//! distributor for one and never reaches a library server. A library that
//! lives on a library server (mode = database) cannot be read here: it is
//! skipped with a note and the parts placed from it stay blank.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use signex_library::PrimitiveRef;
use signex_library::bom_books::{BomLibrary, LibraryRows, lifecycle_book, price_book};
use signex_output::ExportContext;
use signex_output::bom::{LifecycleBook, PriceBook};
use signex_types::project::LibraryEntryKind;
use uuid::Uuid;

use crate::clock::document_facts;
use crate::files::ProjectFiles;
use crate::outcome::Outcome;
use crate::project::Project;
use crate::scope::build_scope;

#[cfg(test)]
pub(crate) mod fixture;
#[cfg(test)]
mod tests;

/// What the BOM's library columns are filled from.
#[derive(Debug, Default)]
pub struct LibraryColumns {
    /// The cached quotes of the declared libraries' rows.
    pub price_book: PriceBook,
    /// The lifecycle word of the declared libraries' rows.
    pub lifecycle_book: LifecycleBook,
    /// `lib_id` to `Library/Symbol` of each placed symbol whose library is
    /// declared and still holds the symbol.
    pub names: HashMap<String, String>,
    /// What could not be read, a line each, for standard error.
    pub notes: Vec<String>,
}

/// The `(library uuid, symbol uuid)` behind each placed symbol's `lib_id`,
/// by `lib_id`. A `lib_id` that is not that pair (a loose `Device:R`) has no
/// library to name it.
fn placed_symbols(ctx: &ExportContext) -> BTreeMap<String, (Uuid, Uuid)> {
    let sheets = ctx
        .sheets
        .iter()
        .map(|sheet| &sheet.schematic)
        .chain(&ctx.netlist_sheets);
    sheets
        .flat_map(|sheet| &sheet.symbols)
        .filter_map(|symbol| {
            let key = PrimitiveRef::parse_key(&symbol.lib_id)?;
            Some((symbol.lib_id.clone(), (key.library_id, key.uuid)))
        })
        .collect()
}

/// Read the libraries `project` declares and build the BOM's library columns
/// for the symbols placed in `ctx`. The cached prices age against the port's
/// clock.
pub(crate) fn read_library_columns(
    files: &dyn ProjectFiles,
    project: &Project,
    ctx: &ExportContext,
) -> LibraryColumns {
    let placed = placed_symbols(ctx);
    let wanted: Vec<(Uuid, Uuid)> = placed
        .values()
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let mut columns = LibraryColumns::default();
    let mut read: Vec<LibraryRows> = Vec::new();
    for (path, refused) in declared_libraries(files, project) {
        if let Some(why) = refused {
            columns.notes.push(skipped(&path, why));
            continue;
        }
        match files.read_library(&path, &wanted) {
            // The app mounts a library once, however often it is listed.
            Ok(rows) if read.iter().any(|r| r.library_id == rows.library_id) => {}
            Ok(rows) => {
                columns.notes.extend(
                    (rows.problems.iter()).map(|problem| format!("BOM: {}: {problem}", rows.name)),
                );
                read.push(rows);
            }
            Err(why) => columns.notes.push(skipped(&path, &why.to_string())),
        }
    }
    let now = DateTime::<Utc>::from_timestamp(files.unix_seconds(), 0).unwrap_or_default();
    let views: Vec<BomLibrary<'_>> = read.iter().map(LibraryRows::as_bom_library).collect();
    columns.price_book = price_book(&views, None, now);
    columns.lifecycle_book = lifecycle_book(&views, None);
    for (lib_id, (library, symbol)) in placed {
        let name = read
            .iter()
            .find(|rows| rows.library_id == library)
            .and_then(|rows| rows.symbol_names.get(&symbol));
        if let Some(name) = name {
            columns.names.insert(lib_id, name.clone());
        }
    }
    columns
}

/// The library files `project` declares, in its order, as the app reads them
/// (`resolve_library_path`: a relative one of any kind from the project
/// folder, #4217), each with why it is not read, if it is not: a
/// project-local library must stay in the project folder, links followed. A
/// shared or global one is read wherever it resolves, relative or not. The
/// BOM's columns and Validate's DRC part bodies (#3663) read the same list.
pub(crate) fn declared_libraries(
    files: &dyn ProjectFiles,
    project: &Project,
) -> Vec<(PathBuf, Option<&'static str>)> {
    project
        .data
        .libraries
        .iter()
        .map(|entry| {
            let path = project.data.resolve_library_path(entry);
            let outside = entry.kind == LibraryEntryKind::ProjectLocal
                && (!path.starts_with(&project.dir)
                    || files.escapes_through_symlink(&project.dir, &path));
            let refused =
                outside.then_some("a project-local library must stay in the project folder");
            (path, refused)
        })
        .collect()
}

fn skipped(path: &Path, why: &str) -> String {
    format!(
        "BOM: library {} skipped, so its parts get no price, lifecycle or library name: {why}",
        path.display()
    )
}

/// The library columns of the project at `project`, as `bom` fills them: the
/// same books and names the GUI builds from its open libraries, for a caller
/// that wants to compare the two (the app's parity tests).
pub fn library_columns(
    project: &Path,
    files: &dyn ProjectFiles,
) -> Result<LibraryColumns, Outcome> {
    let facts = document_facts(files.unix_seconds());
    let scope = build_scope(files, project, "BOM", false, facts)?;
    Ok(read_library_columns(files, &scope.project, &scope.ctx))
}
