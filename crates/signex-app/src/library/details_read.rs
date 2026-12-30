//! Off-thread read behind the Components panel details section and the
//! Library Browser preview: the row, its symbol and its footprint. Pure IO,
//! no app state, so it runs in `spawn_blocking`. It lives in the library
//! layer, not under `panels/`, so library state can name its error without
//! reaching into a panel module (#2737).

use signex_library::primitive::PrimitiveRef;
use signex_library::{ComponentRow, Footprint, LibraryAdapter, LibraryError, RowId, Symbol};
use uuid::Uuid;

use crate::library::access::LibraryAccess;
use crate::library::editor::footprint::canvas::PreviewFootprint;
use crate::library::state::ComponentsPanelRowKey;
use crate::panels::components_panel::details::{ComponentDetails, FootprintOption};

/// The way to each open library, by library id.
pub type MountedLibraries = Vec<(Uuid, LibraryAccess)>;

/// The open library a reference points into.
fn owner_of<'a>(
    libraries: &'a MountedLibraries,
    reference: &PrimitiveRef,
) -> Result<&'a LibraryAccess, String> {
    libraries
        .iter()
        .find(|(id, _)| *id == reference.library_id)
        .map(|(_, library)| library)
        .ok_or_else(|| format!("its library {} is not open", reference.library_id))
}

/// The library a row is read from: an open one, or one opened for this read
/// alone (an import's staged library).
pub trait RowLibrary {
    fn library_id(&self) -> Uuid;
    fn read_row(&self, table: &str, row: RowId) -> Result<ComponentRow, LibraryError>;
    fn get_symbol(&self, uuid: Uuid) -> Result<Symbol, LibraryError>;
    fn get_footprint(&self, uuid: Uuid) -> Result<Footprint, LibraryError>;
}

impl<T: LibraryAdapter> RowLibrary for T {
    fn library_id(&self) -> Uuid {
        LibraryAdapter::library_id(self)
    }

    fn read_row(&self, table: &str, row: RowId) -> Result<ComponentRow, LibraryError> {
        LibraryAdapter::read_row(self, table, row)
    }

    fn get_symbol(&self, uuid: Uuid) -> Result<Symbol, LibraryError> {
        LibraryAdapter::get_symbol(self, uuid)
    }

    fn get_footprint(&self, uuid: Uuid) -> Result<Footprint, LibraryError> {
        LibraryAdapter::get_footprint(self, uuid)
    }
}

impl RowLibrary for LibraryAccess {
    fn library_id(&self) -> Uuid {
        LibraryAccess::library_id(self)
    }

    fn read_row(&self, table: &str, row: RowId) -> Result<ComponentRow, LibraryError> {
        LibraryAccess::read_row(self, table, row)
    }

    fn get_symbol(&self, uuid: Uuid) -> Result<Symbol, LibraryError> {
        LibraryAccess::get_symbol(self, uuid)
    }

    fn get_footprint(&self, uuid: Uuid) -> Result<Footprint, LibraryError> {
        LibraryAccess::get_footprint(self, uuid)
    }
}

/// The row itself could not be read: which row, and the adapter's reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowReadError {
    pub table: String,
    pub row_id: RowId,
    /// The library adapter's own error text.
    pub reason: String,
}

impl std::fmt::Display for RowReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Could not read row {} of table {}: {}",
            self.row_id, self.table, self.reason
        )
    }
}

/// Read what the details section shows for `key` through the open
/// `libraries` (no re-open per click). The row must read; a symbol or
/// footprint that cannot is reported in `notes` and left out.
pub fn load_details(
    key: &ComponentsPanelRowKey,
    own: &impl RowLibrary,
    libraries: &MountedLibraries,
) -> Result<ComponentDetails, RowReadError> {
    let row_id: RowId = key.row_id;
    let row = own.read_row(&key.table, row_id).map_err(|e| RowReadError {
        table: key.table.clone(),
        row_id,
        reason: e.to_string(),
    })?;

    let mut notes = Vec::new();
    let reference = row.symbol_ref;
    let read = if reference.library_id == own.library_id() {
        own.get_symbol(reference.uuid).map_err(|e| e.to_string())
    } else {
        owner_of(libraries, &reference)
            .and_then(|a| a.get_symbol(reference.uuid).map_err(|e| e.to_string()))
    };
    let symbol = match read {
        Ok(symbol) => Some(symbol.to_lib_symbol(crate::library::place::lib_id_of(&reference))),
        Err(why) => {
            notes.push(format!("Symbol not available: {why}"));
            None
        }
    };
    let mut read_footprint = |reference: &PrimitiveRef| {
        let read = if reference.library_id == own.library_id() {
            own.get_footprint(reference.uuid).map_err(|e| e.to_string())
        } else {
            owner_of(libraries, reference)
                .and_then(|a| a.get_footprint(reference.uuid).map_err(|e| e.to_string()))
        };
        match read {
            Ok(footprint) => Some(PreviewFootprint::build(&footprint)),
            Err(why) => {
                notes.push(format!("Footprint not available: {why}"));
                None
            }
        }
    };
    let footprint = row.footprint_ref.as_ref().and_then(&mut read_footprint);
    // The alternates are read with the rest, so switching the picker is
    // instant and needs no second read (#1234).
    let alternate_footprints = row
        .alternate_footprints
        .iter()
        .map(|binding| {
            let preview = read_footprint(&binding.footprint);
            FootprintOption {
                reference: binding.footprint,
                name: preview.as_ref().map_or_else(
                    || format!("Footprint {}", short_id(&binding.footprint)),
                    |p| p.name.clone(),
                ),
                preview,
            }
        })
        .collect();

    Ok(ComponentDetails {
        internal_pn: row.internal_pn.to_string(),
        class: row.class.as_str().to_owned(),
        lifecycle: format!("{:?}", row.state),
        state: row.state,
        manufacturer: row.primary_mpn.manufacturer.clone(),
        mpn: row.primary_mpn.mpn.clone(),
        description: row.description.clone(),
        has_footprint_ref: row.footprint_ref.is_some(),
        symbol_unbound: row.is_symbol_unbound(),
        footprint_unbound: row.is_footprint_unbound(),
        symbol,
        footprint,
        default_footprint: row.footprint_ref,
        alternate_footprints,
        parameters: row
            .parameters
            .iter()
            .map(|(name, value)| (name.clone(), value.display()))
            .collect(),
        notes,
    })
}

/// The first eight characters of a primitive's id, for a footprint whose name
/// could not be read.
fn short_id(reference: &PrimitiveRef) -> String {
    reference
        .uuid
        .simple()
        .to_string()
        .chars()
        .take(8)
        .collect()
}
