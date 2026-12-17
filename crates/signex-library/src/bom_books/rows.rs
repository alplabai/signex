//! The rows of one library, read through an adapter for the BOM's library
//! columns: what `signex-batch` hands to [`super::price_book`] and
//! [`super::lifecycle_book`] for each library a project declares.

use std::collections::HashMap;

use uuid::Uuid;

use super::BomLibrary;
use crate::adapter::{LibraryAdapter, LibraryError};
use crate::component::ComponentRow;
use crate::pricing::RowPricing;

/// A library's rows, their cached prices and the names of the symbols the
/// project places, read once.
#[derive(Debug, Clone, Default)]
pub struct LibraryRows {
    pub library_id: Uuid,
    /// The library's own name, as the BOM's LibRef column leads with it.
    pub name: String,
    pub tables: HashMap<String, Vec<ComponentRow>>,
    pub pricing: HashMap<Uuid, RowPricing>,
    /// `"<library name>/<symbol name>"` of each wanted symbol the library
    /// holds, by symbol uuid.
    pub symbol_names: HashMap<Uuid, String>,
    /// What could not be read, one line each, for the caller to say. A table
    /// that fails to read is kept empty and a failed price read leaves its
    /// table unpriced, so one bad table does not sink the library (as when
    /// the GUI mounts it).
    pub problems: Vec<String>,
}

impl LibraryRows {
    /// Read every table of `adapter`, its cached prices, and the name of each
    /// of `symbols` the library holds. `symbols` are `(library uuid, symbol
    /// uuid)` pairs, as a placed symbol's `lib_id` spells them: a pair of
    /// another library is passed over, so the caller hands every library the
    /// same list. Only the tables list failing is an error: nothing of the
    /// library is known then.
    pub fn read(
        adapter: &dyn LibraryAdapter,
        symbols: impl IntoIterator<Item = (Uuid, Uuid)>,
    ) -> Result<Self, LibraryError> {
        let manifest = adapter.manifest();
        let mut rows = Self {
            library_id: manifest.library.library_id,
            name: manifest.library.name.clone(),
            ..Self::default()
        };
        for table in adapter.list_tables()? {
            match adapter.table_pricing(&table) {
                Ok(cached) => rows.pricing.extend(cached),
                Err(error) => rows
                    .problems
                    .push(format!("table {table}: cached prices not read: {error}")),
            }
            match adapter.read_table(&table) {
                Ok(read) => {
                    rows.tables.insert(table, read);
                }
                Err(error) => {
                    rows.problems
                        .push(format!("table {table}: rows not read: {error}"));
                    rows.tables.insert(table, Vec::new());
                }
            }
        }
        let own = rows.library_id;
        for symbol in symbols
            .into_iter()
            .filter(|(library, _)| *library == own)
            .map(|(_, symbol)| symbol)
        {
            match adapter.get_symbol(symbol) {
                Ok(found) => {
                    rows.symbol_names
                        .insert(symbol, format!("{}/{}", rows.name, found.name));
                }
                // A symbol the library no longer holds has no name; any other
                // failure says nothing about it.
                Err(LibraryError::NotFound(_)) => {}
                Err(error) => rows
                    .problems
                    .push(format!("symbol {symbol}: not read: {error}")),
            }
        }
        Ok(rows)
    }

    /// The view the book builders take.
    pub fn as_bom_library(&self) -> BomLibrary<'_> {
        BomLibrary {
            library_id: self.library_id,
            tables: &self.tables,
            pricing: &self.pricing,
        }
    }
}
