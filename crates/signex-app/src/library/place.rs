//! Off-thread half of the place-from-library flow (#364): open the library,
//! read the picked row and its `.snxsym`, convert to a `LibSymbol`.
//!
//! Pure IO + conversion with no app state, so it can run in
//! `spawn_blocking`; the `update`-side half is
//! `app/handlers/library_place.rs`.
//!
//! Every library here is opened to read (`read_open::open_reader`):
//! placing never needs the Git history, so a library mounted read-only for
//! want of it (Skip for now, mockup row 138) still places. A library-server
//! library is refused with why rather than read as a local copy.

use std::path::{Path, PathBuf};

use signex_library::RowId;
use signex_library::primitive::PrimitiveRef;
use signex_types::image_asset::ImageReadError;
use uuid::Uuid;

use super::messages::{
    BoardPartError, LibraryPicture, ResolvedBoardPart, ResolvedPlacement, ResolvedSymbolChoice,
};
use super::read_open::open_reader;

/// Read `row_id` of `table` from the `.snxlib` at `library_path` and
/// resolve its symbol. `lib_id` is `"<library uuid>:<symbol uuid>"`.
///
/// A row may bind a symbol living in another library (the primitive
/// picker lists symbols from every open library); `open_libraries` maps
/// each open library's id to its path so the worker can open that one
/// too. The library id stamped on the placement is the row's own.
pub fn resolve_placement(
    library_path: &Path,
    table: &str,
    row_id: RowId,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<ResolvedPlacement, String> {
    resolve_placement_of(library_path, table, row_id, None, None, open_libraries)
}

/// [`resolve_placement`] built with the footprint `footprint` names: the
/// row's default when `None`, else one of its alternates (#1234).
pub fn resolve_placement_with_footprint(
    library_path: &Path,
    table: &str,
    row_id: RowId,
    footprint: Option<PrimitiveRef>,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<ResolvedPlacement, String> {
    resolve_placement_of(library_path, table, row_id, None, footprint, open_libraries)
}

/// [`resolve_placement_with_footprint`] for a board (#2364), with the board
/// footprint the part lands as: `footprint` when set, else the row's
/// default. A row with no footprint, or one the board cannot hold, is
/// refused with why.
pub fn resolve_board_part(
    library_path: &Path,
    table: &str,
    row_id: RowId,
    footprint: Option<PrimitiveRef>,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<ResolvedBoardPart, BoardPartError> {
    let own = open_reader(library_path, &[]).map_err(|e| {
        BoardPartError::Read(format!("Could not open {}: {e}", library_path.display()))
    })?;
    let row = own.read_row(table, row_id).map_err(|e| {
        BoardPartError::Read(format!("Could not read row {row_id} of table {table}: {e}"))
    })?;
    let lookup = |address: &PrimitiveRef, _version: &str| {
        if address.library_id == own.library_id() {
            return own.get_footprint(address.uuid).ok();
        }
        let (_, path) = open_libraries
            .iter()
            .find(|(id, _)| *id == address.library_id)?;
        open_reader(path, &[])
            .ok()?
            .get_footprint(address.uuid)
            .ok()
    };
    let board_footprint = signex_library::part_footprint::resolve_part_footprint(
        &row,
        footprint.as_ref(),
        lookup,
        &mut crate::app::engine_ids::app_ids(),
    )
    .map_err(|why| BoardPartError::Refused {
        part: row.internal_pn.to_string(),
        reason: why.to_string(),
    })?;
    let placement =
        resolve_placement_with_footprint(library_path, table, row_id, footprint, open_libraries)
            .map_err(BoardPartError::Read)?;
    Ok(ResolvedBoardPart {
        placement,
        footprint: board_footprint.footprint,
    })
}

/// The library footprint `address` in its board form, its latest version
/// read from the open library that holds it (#2366). A footprint the board
/// cannot hold is refused with why.
pub fn resolve_library_footprint(
    address: &PrimitiveRef,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<signex_types::pcb::Footprint, String> {
    let (_, path) = open_libraries
        .iter()
        .find(|(id, _)| *id == address.library_id)
        .ok_or_else(|| format!("its library {} is not open", address.library_id))?;
    let adapter =
        open_reader(path, &[]).map_err(|e| format!("could not open {}: {e}", path.display()))?;
    signex_library::part_footprint::resolve_named_footprint(
        address,
        |a, _version| adapter.get_footprint(a.uuid).ok(),
        &mut crate::app::engine_ids::app_ids(),
    )
    .map(|resolved| resolved.footprint)
    .map_err(|why| why.to_string())
}

/// [`resolve_placement`] for the drawing `chosen` and the footprint
/// `chosen_footprint` name: the row's defaults when `None`, else one of its
/// alternates (refused when the row no longer offers it).
pub fn resolve_placement_of(
    library_path: &Path,
    table: &str,
    row_id: RowId,
    chosen: Option<PrimitiveRef>,
    chosen_footprint: Option<PrimitiveRef>,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<ResolvedPlacement, String> {
    let adapter = open_reader(library_path, &[])
        .map_err(|e| format!("Could not open {}: {e}", library_path.display()))?;
    let library_id = adapter.library_id();
    let row = adapter
        .read_row(table, row_id)
        .map_err(|e| format!("Could not read row {row_id} of table {table}: {e}"))?;
    let reference = chosen.unwrap_or(row.symbol_ref);
    let (symbol, owner) = read_symbol(&*adapter, &row, &reference, open_libraries)?;
    let pictures = read_pictures(owner.as_deref().unwrap_or(&*adapter), &symbol);

    let lib_id = lib_id_of(&reference);
    let is_flag = is_power_flag(&symbol);
    let is_power = is_power_symbol(&symbol);
    let value = if is_flag {
        // A flag marks a net as driven; it must not name it, and an empty
        // value keeps it out of the netlist's by-name joining.
        String::new()
    } else if is_power {
        power_port_net_name(&symbol)
    } else {
        row.placed_value(&symbol.comment)
    };
    if let Some(footprint) = chosen_footprint
        .as_ref()
        .filter(|f| !row.binds_footprint(f))
    {
        return Err(format!(
            "{} no longer offers footprint {}.",
            row.internal_pn, footprint.uuid
        ));
    }
    // The default is the absence of a choice, so a stamp never pins it.
    let chosen_footprint = chosen_footprint.filter(|f| row.footprint_ref != Some(*f));
    let footprint = read_footprint_name(&*adapter, &row, chosen_footprint.as_ref(), open_libraries);
    // An unreadable footprint leaves the stamp's footprint key absent
    // (unknown), not empty: "the row offered nothing" would be a claim.
    let stamp = row_stamp(&row, footprint.as_ref().ok(), chosen_footprint.as_ref());
    Ok(ResolvedPlacement {
        lib_symbol: symbol.to_lib_symbol(lib_id.clone()),
        lib_id,
        library_id,
        row_id: row.row_id,
        library_version: row.version.clone(),
        internal_pn: row.internal_pn.to_string(),
        value,
        is_power,
        net_tie: symbol.component_type == signex_library::ComponentType::NetTie,
        prefix: signex_types::designator::placement_prefix(&symbol.designator),
        class: row.class.as_str().to_owned(),
        prefix_override: row.designator_prefix_override().map(str::to_owned),
        footprint: footprint_or_warn(&row, footprint),
        stamp,
        datasheet: match &row.datasheet {
            signex_library::DatasheetRef::Url { url } => url.trim().to_string(),
            signex_library::DatasheetRef::HashPinned { .. } => String::new(),
        },
        fields: part_fields(&row),
        field_anchors: symbol.field_anchors(),
        pictures,
    })
}

/// The pictures of `symbol` (#4367), read through `library`, the adapter
/// of the library that holds it (ADR-0006, "One IO path"), and checked as a
/// placed image file is. A picture that cannot be read is carried with why:
/// the part still places. Update from library reads them the same way.
pub(crate) fn read_pictures(
    library: &dyn signex_library::LibraryAdapter,
    symbol: &signex_library::primitive::Symbol,
) -> Vec<LibraryPicture> {
    let mut pictures: Vec<LibraryPicture> = Vec::new();
    for image in symbol.images() {
        if pictures
            .iter()
            .any(|p| p.file == image.file && p.hash == image.hash)
        {
            continue;
        }
        pictures.push(LibraryPicture {
            file: image.file.clone(),
            hash: image.hash.clone(),
            read: read_picture(library, &image.file, &image.hash),
        });
    }
    pictures
}

/// The checked bytes of the picture `file` with content `hash` that
/// `library` holds.
pub(crate) fn read_picture(
    library: &dyn signex_library::LibraryAdapter,
    file: &str,
    hash: &str,
) -> Result<std::sync::Arc<[u8]>, ImageReadError> {
    use signex_library::adapter::LibraryError;

    let file =
        signex_types::image_asset::checked_asset_path(file).map_err(ImageReadError::Refused)?;
    let bytes = library.read_picture(&file).map_err(|error| match error {
        LibraryError::NotFound(_) => {
            ImageReadError::Unreadable(signex_output::svg::FILE_NOT_THERE.to_string())
        }
        other => ImageReadError::Unreadable(other.to_string()),
    })?;
    signex_output::svg::verify_placed_image(&bytes, hash)?;
    Ok(bytes.into())
}

/// The footprint name a placement stamps on the symbol, where ERC, the
/// netlist and the BOM read it (#1842); empty when the row binds none. A
/// footprint that cannot be read is reported and leaves the field empty, so
/// the placement still goes ahead.
fn footprint_or_warn(row: &signex_library::ComponentRow, read: Result<String, String>) -> String {
    read.unwrap_or_else(|why| {
        crate::diagnostics::log_warning(format!(
            "The footprint of {} could not be read ({why}); the placed part has no footprint.",
            row.internal_pn
        ));
        String::new()
    })
}

/// What a part placed from `row` agrees with it on (#2004 item 7).
/// `footprint` is `None` when it could not be read; `chosen` is the
/// alternate footprint the part is built with, `None` for the default.
fn row_stamp(
    row: &signex_library::ComponentRow,
    footprint: Option<&String>,
    chosen: Option<&PrimitiveRef>,
) -> signex_types::schematic::RowStamp {
    signex_types::schematic::RowStamp {
        footprint: footprint.cloned(),
        footprint_ref: chosen.map(lib_id_of),
        manufacturer: Some(row.primary_mpn.manufacturer.clone()),
        mpn: Some(row.primary_mpn.mpn.clone()),
        version: Some(row.version.clone()),
        ..signex_types::schematic::RowStamp::new(row.row_id)
    }
}

/// The name of the footprint `row` binds (empty when it binds none), or why
/// it could not be read. `chosen` is an alternate the part was built with; a
/// choice the row does not offer reads the default. Silent: each caller words
/// its own report.
pub(crate) fn read_footprint_name(
    own: &dyn signex_library::LibraryAdapter,
    row: &signex_library::ComponentRow,
    chosen: Option<&PrimitiveRef>,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<String, String> {
    let Some(reference) = chosen
        .filter(|c| row.binds_footprint(c))
        .copied()
        .or(row.footprint_ref)
    else {
        return Ok(String::new());
    };
    let read = if reference.library_id == own.library_id() {
        own.get_footprint(reference.uuid).map_err(|e| e.to_string())
    } else {
        open_libraries
            .iter()
            .find(|(id, _)| *id == reference.library_id)
            .ok_or_else(|| format!("its library {} is not open", reference.library_id))
            .and_then(|(_, path)| open_reader(path, &[]).map_err(|e| e.to_string()))
            .and_then(|a| a.get_footprint(reference.uuid).map_err(|e| e.to_string()))
    };
    read.map(|footprint| footprint.name)
}

/// The identity fields a placed part carries for `row`: its manufacturer
/// and part number (an empty one clears the field) and every parameter.
fn part_fields(row: &signex_library::ComponentRow) -> Vec<(String, String)> {
    let mut fields = vec![
        (
            "Manufacturer".to_string(),
            row.primary_mpn.manufacturer.clone(),
        ),
        ("MPN".to_string(), row.primary_mpn.mpn.clone()),
    ];
    fields.extend(
        row.parameters
            .iter()
            .map(|(key, value)| (key.clone(), value.display())),
    );
    fields
}

/// `"<library uuid>:<symbol uuid>"` for a symbol reference.
pub fn lib_id_of(reference: &PrimitiveRef) -> String {
    format!("{}:{}", reference.library_id, reference.uuid)
}

/// Read the symbol `reference` names, with the library that holds it when
/// that is not the row's own (`own`): another open library (the worker gets
/// an id-to-path map); a library that is not open is reported by name.
fn read_symbol(
    own: &dyn signex_library::LibraryAdapter,
    row: &signex_library::ComponentRow,
    reference: &PrimitiveRef,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<(signex_library::primitive::Symbol, Option<OwnerLibrary>), String> {
    if !row.binds_symbol(reference) {
        return Err(format!(
            "{} no longer offers symbol {}.",
            row.internal_pn, reference.uuid
        ));
    }
    if reference.library_id == own.library_id() {
        return own
            .get_symbol(reference.uuid)
            .map(|symbol| (symbol, None))
            .map_err(|e| format!("Could not read the symbol of {}: {e}", row.internal_pn));
    }
    let owner = open_libraries
        .iter()
        .find(|(id, _)| *id == reference.library_id)
        .map(|(_, path)| path)
        .ok_or_else(|| {
            format!(
                "The symbol of {} lives in library {}, which is not open. Open it and try again.",
                row.internal_pn, reference.library_id
            )
        })?;
    let adapter =
        open_reader(owner, &[]).map_err(|e| format!("Could not open {}: {e}", owner.display()))?;
    adapter
        .get_symbol(reference.uuid)
        .map(|symbol| (symbol, Some(adapter)))
        .map_err(|e| format!("Could not read the symbol of {}: {e}", row.internal_pn))
}

/// The library a row's symbol was read from when it is not the row's own:
/// its pictures are read through it too.
type OwnerLibrary = std::sync::Arc<dyn signex_library::LibraryAdapter>;

/// Read the drawing `reference` of a row and convert it for embedding on a
/// sheet. The switch to an alternate registers this copy next to the
/// placed symbol.
pub fn resolve_symbol_choice(
    library_path: &Path,
    table: &str,
    row_id: RowId,
    reference: PrimitiveRef,
    open_libraries: &[(Uuid, PathBuf)],
) -> Result<ResolvedSymbolChoice, String> {
    let adapter = open_reader(library_path, &[])
        .map_err(|e| format!("Could not open {}: {e}", library_path.display()))?;
    let row = adapter
        .read_row(table, row_id)
        .map_err(|e| format!("Could not read row {row_id} of table {table}: {e}"))?;
    let (symbol, _) = read_symbol(&*adapter, &row, &reference, open_libraries)?;
    let lib_id = lib_id_of(&reference);
    Ok(ResolvedSymbolChoice {
        lib_symbol: symbol.to_lib_symbol(lib_id.clone()),
        lib_id,
    })
}

/// A power port or power flag: it places as an `is_power` symbol, so the
/// schematic draws no pin number or name on it. The symbol editor reads the
/// same rule.
pub(crate) fn is_power_symbol(symbol: &signex_library::primitive::Symbol) -> bool {
    is_power_flag(symbol) || is_power_port(symbol)
}

/// A power flag: designator prefix `#FLG` (`"#FLG?"`).
fn is_power_flag(symbol: &signex_library::primitive::Symbol) -> bool {
    signex_types::designator::placement_prefix(&symbol.designator) == "#FLG"
}

/// A power port: its only pin is a `PinDirection::PowerInput` pin (the stock
/// `GND` / `VCC` symbols). Flags are handled separately.
fn is_power_port(symbol: &signex_library::primitive::Symbol) -> bool {
    use signex_library::primitive::PinDirection;
    !is_power_flag(symbol)
        && matches!(symbol.pins.as_slice(), [pin] if pin.electrical == PinDirection::PowerInput)
}

/// The global net name a power port stamps: its comment, or the pin name
/// when the comment is empty or the `*` placeholder.
fn power_port_net_name(symbol: &signex_library::primitive::Symbol) -> String {
    if !super::part_label::is_unset_value(&symbol.comment) {
        return symbol.comment.trim().to_owned();
    }
    symbol
        .pins
        .first()
        .map(|p| p.name.trim().to_owned())
        .unwrap_or_default()
}
