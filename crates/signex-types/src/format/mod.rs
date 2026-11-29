//! Signex native file formats — `.snxsch` (schematic) and `.snxpcb` (PCB).
//!
//! Wire format: TOML envelope + TSV bulk-block pattern (matches
//! `.snxlib` / `.snxsym` / `.snxfpt` from the v0.9 library refactor).
//! The first lines of every file are a TOML manifest (`format`, IDs).
//! For each bulk entity type, a single TOML table emits a `content`
//! key whose value is a literal multi-line TSV string — the first row
//! is the column header, subsequent rows are data, columns are
//! whitespace-separated. Hierarchical or rare-field data (zone
//! polygons, the stackup, custom properties) lives in regular TOML
//! sub-tables alongside the TSV blocks.
//!
//! `.snxprj` (project) is the one native format that is not TOML+TSV: it
//! is pretty-printed JSON (`crate::project`). The v0.9 cutover scoped
//! itself to document formats and left the project file alone; JSON
//! persistence for it landed afterwards (0222a07c) with no recorded reason
//! to prefer JSON. It is a small flat pointer record with no bulk rows, so
//! the TSV blocks would add nothing. It carries a `snxprj/1` format token
//! and preserves unknown keys (#788). See `docs/architecture/snxprj-format.md`.
//!
//! These types are the canonical Signex schema. Standard I/O — when it
//! returns via the `signex-standard-import` companion repo (GPL-3.0) —
//! translates to/from these types at the file-format boundary; no
//! Standard-shaped types live in this codebase.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[cfg(test)]
use crate::format_version::FormatVersion;
use crate::format_version::FormatVersionError;
use crate::pcb::{PcbBoard, Zone};
use crate::schematic::SchematicSheet;

mod board_dimension;
mod board_free;
mod board_layout_plan;
mod board_options;
mod board_panel;
mod board_sketch;
mod board_teardrops;
mod body_storage;
mod drawn_copper;
mod extras;
mod finite_toml;
mod header_id;
mod image_rows;
mod length_groups;
mod load_repair;
mod note_format_extras;
mod note_layout_extras;
mod pad_shape_cells;
mod pad_thermal_cells;
mod page_extras;
mod pcb_cells;
mod pcb_footprints;
mod pcb_rooms;
mod pcb_row_columns;
mod pcb_rows;
mod pcb_token;
mod pcb_uuid_repair;
mod pour_cutouts;
mod refinement_extras;
mod sch_rows;
mod sch_token;
mod stackup;
mod text_extents_extras;
mod text_size_repair;
mod tsv;
mod units;
mod unknown;
mod unknown_columns;
mod uuid_repair;
mod wire_color_repair;

#[cfg(test)]
mod board_dimension_kind_tests;
#[cfg(test)]
mod board_dimension_tests;
#[cfg(test)]
mod board_free_tests;
#[cfg(test)]
mod board_layout_plan_tests;
#[cfg(test)]
mod board_linear_suppression_tests;
#[cfg(test)]
mod board_options_tests;
#[cfg(test)]
mod board_pattern_token_tests;
#[cfg(test)]
mod board_pour_corner_tests;
#[cfg(test)]
mod board_sketch_targets_tests;
#[cfg(test)]
mod board_sketch_tests;
#[cfg(test)]
mod board_teardrops_tests;
#[cfg(test)]
mod body_style_tests;
#[cfg(test)]
mod bus_entry_tests;
#[cfg(test)]
mod bus_style_tests;
#[cfg(test)]
mod curve_drawing_tests;
#[cfg(test)]
mod directive_tests;
#[cfg(test)]
mod drawing_placement_tests;
#[cfg(test)]
mod drawn_copper_tests;
#[cfg(test)]
mod extras_unknown_tests;
#[cfg(test)]
mod font_family_tests;
#[cfg(test)]
mod integrity_tests;
#[cfg(test)]
mod length_groups_tests;
#[cfg(test)]
mod library_link_tests;
#[cfg(test)]
mod net_colors_tests;
#[cfg(test)]
mod net_tie_tests;
#[cfg(test)]
mod no_erc_tests;
#[cfg(test)]
mod non_finite_tests;
#[cfg(test)]
mod note_format_tests;
#[cfg(test)]
mod note_layout_tests;
#[cfg(test)]
mod object_lock_tests;
#[cfg(test)]
mod part_field_expression_tests;
#[cfg(test)]
mod pcb_component_tests;
#[cfg(test)]
mod pcb_footprints_tests;
#[cfg(test)]
mod pcb_layer_tests;
#[cfg(test)]
mod pcb_lib_ref_tests;
#[cfg(test)]
mod pcb_lock_name_tests;
#[cfg(test)]
mod pcb_pad_shape_tests;
#[cfg(test)]
mod pcb_pad_thermal_tests;
#[cfg(test)]
mod pcb_rooms_tests;
#[cfg(test)]
mod pcb_route_attrs_tests;
#[cfg(test)]
mod pcb_stack_tests;
#[cfg(test)]
mod pcb_uuid_repair_tests;
#[cfg(test)]
mod pocket_depth_tests;
#[cfg(test)]
mod pour_cutouts_tests;
#[cfg(test)]
mod refinement_tests;
#[cfg(test)]
mod sheet_frame_tests;
#[cfg(test)]
mod sheet_page_tests;
#[cfg(test)]
mod sheet_variables_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_extents_tests;
#[cfg(test)]
mod unknown_columns_tests;
#[cfg(test)]
mod unknown_tests;
#[cfg(test)]
mod unknown_value_type_tests;
#[cfg(test)]
mod version_tests;
#[cfg(test)]
mod wire_color_tests;
#[cfg(test)]
mod zone_pour_shape_tests;
#[cfg(test)]
mod zone_shelved_tests;
#[cfg(test)]
mod zone_unfilled_tests;

// Public API re-exports — preserve the `format::…` import paths that
// signex-app / signex-engine / signex-output rely on.
pub use board_dimension::{board_uses_dimension_style, dimension_uses_style};
pub use body_storage::BodyStorage;
pub use drawn_copper::board_has_drawn_copper;
pub use header_id::document_id_in_header;
pub use load_repair::{RepairedObject, SheetLoadRepair};
pub use pcb_rows::{
    PcbFootprintRow, PcbPadRow, PcbTrackRow, PcbViaRow, parse_pcb_layer, pcb_layer_token,
};
pub use pcb_token::{
    SNXPCB_FORMAT_BOARD_SKETCH_TARGETS, SNXPCB_FORMAT_LAYER_COLORS, SNXPCB_FORMAT_POCKETS,
    SNXPCB_FORMAT_ROOMS, SNXPCB_FORMAT_V1, SNXPCB_FORMAT_V1_8, SNXPCB_FORMAT_V1_9,
    SNXPCB_FORMAT_V1_10, SNXPCB_FORMAT_V1_11, SNXPCB_FORMAT_V1_12, SNXPCB_FORMAT_V1_13,
    SNXPCB_VERSION, snxpcb_opens_read_only, snxpcb_read, snxpcb_refuse_save, snxpcb_token,
};
pub use sch_rows::{SchComponentRow, SchJunctionRow, SchLabelRow, SchWireRow};
pub use sch_token::{
    SNXSCH_FORMAT_BUS_STYLE, SNXSCH_FORMAT_CURVES, SNXSCH_FORMAT_NO_ERC_RULES,
    SNXSCH_FORMAT_PROJECT_BODIES, SNXSCH_FORMAT_REFINEMENT, SNXSCH_FORMAT_V1, SNXSCH_VERSION,
    snxsch_token,
};
pub use text_size_repair::MAX_TEXT_SIZE_MM;
pub use tsv::{parse_tsv_block, write_tsv_block};
pub(crate) use units::nm_to_mm;
pub use units::{NonFiniteField, mm_as_stored_nm};
pub use unknown::{BoardUnknown, SheetUnknown, UnknownFields};
pub use unknown_columns::{MAX_FOREIGN_COLUMN_NAME_BYTES, MAX_FOREIGN_COLUMNS, UnknownColumns};

// Subtree-internal helpers used by the container types below.
use extras::{
    BoardExtras, FootprintExtras, JunctionExtras, PadExtras, PcbExtras, PcbExtrasRaw, SchExtrasRaw,
    SheetExtras, SymbolExtras,
};
use pcb_rows::{
    footprint_to_row, pad_to_row, rows_to_tracks, rows_to_vias, track_to_row, via_to_row,
};
use sch_rows::{
    junction_to_row, label_to_row, row_to_junction, row_to_label, row_to_symbol, row_to_wire,
    symbol_to_row, wire_to_row,
};
use tsv::{parse_optional_block, write_tsv_section};

// The format version tokens are in `pcb_token` and `sch_token`.

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum FormatError {
    #[error("toml serialisation failed: {0}")]
    TomlSerialize(#[from] toml::ser::Error),
    #[error("toml deserialisation failed: {0}")]
    TomlDeserialize(#[from] toml::de::Error),
    #[error("non-finite number (nan/inf) at `{path}`; fix the value to open this file")]
    NonFiniteNumber { path: String },
    #[error(transparent)]
    Version(#[from] FormatVersionError),
    #[error(
        "footprints {first:?} and {second:?} share uuid {uuid}; pads are keyed by footprint \
         uuid, so their pads cannot be told apart"
    )]
    DuplicateFootprintUuid {
        uuid: String,
        first: String,
        second: String,
    },
    #[error("stackup lists {types} layer_types for {layers} layers")]
    LayerTypesExceedLayers { layers: usize, types: usize },
    #[error("stackup lists {ids} layer_ids for {layers} layers")]
    LayerIdsLengthMismatch { layers: usize, ids: usize },
    #[error("stackup layer_ids repeat id {id}; each layer needs a distinct id")]
    DuplicateLayerId { id: u8 },
    #[error(
        "TSV block {block:?}: header has {expected} columns ({columns:?}), data row {row} has {got}"
    )]
    TsvCellCountMismatch {
        block: String,
        row: usize,
        got: usize,
        expected: usize,
        columns: Vec<String>,
    },
    #[error(
        "TSV block {block:?}: header has {got_count} columns, the first {} of them {got:?}, \
         and lacks a known column of {expected:?}",
        got.len()
    )]
    TsvHeaderMismatch {
        block: String,
        /// The first few header names, each cut to a short prefix, so a
        /// hostile header cannot flood the Messages panel.
        got: Vec<String>,
        /// How many columns the header really has.
        got_count: usize,
        expected: Vec<String>,
    },
    #[error("TSV block {block:?}: header repeats column {column:?}")]
    TsvDuplicateColumn {
        block: String,
        /// Cut to a short prefix; the name is untrusted.
        column: String,
    },
    #[error(
        "TSV block {block:?}: {count} foreign columns exceeds the limit of {max}; \
         the first column over the limit is {first_over:?}...{} \
         (refusing rather than drop columns)",
        unknown_columns::objects_clause(objects, *more_objects)
    )]
    TsvTooManyForeignColumns {
        block: String,
        count: usize,
        max: usize,
        /// First characters of the first foreign column past the cap, so
        /// the user can tell which rows to remove.
        first_over: String,
        /// Objects (uuid, plus designator/kind where the row has them)
        /// carrying a column past the cap, bounded; empty on the read
        /// side, where no object exists yet.
        objects: Vec<String>,
        /// Objects past the bounded list in `objects`.
        more_objects: usize,
    },
    #[error(
        "TSV block {block:?}: foreign column {column:?} has the name of a known column \
         (refusing to write a header the loader would reject)"
    )]
    TsvForeignColumnShadowsKnown { block: String, column: String },
    /// #2212: the sheet never got its project's bodies, so it cannot embed them.
    #[error("the sheet's library symbol bodies were not read from its project; not saved")]
    BodiesNotLoaded,
    /// #2212: a refs-only save would leave out a body the project lacks.
    #[error("the project lacks the library symbol body {body_ref}; the sheet was not saved")]
    BodyNotInProject { body_ref: String },
    #[error(
        "TSV block {block:?}: foreign column name {prefix:?}... is {len} bytes, \
         over the limit of {max} (refusing to load rather than truncate it)"
    )]
    TsvForeignColumnNameTooLong {
        block: String,
        /// First characters of the name, for identification only.
        prefix: String,
        len: usize,
        max: usize,
    },
    #[error("block {block:?}: row {row} field {field:?} value {value:?} cannot be saved: {why}")]
    UnwritableField {
        block: String,
        row: usize,
        field: String,
        value: String,
        why: String,
    },
    #[error("TSV block {block:?}: row {row} field {field:?} parse error: {message}")]
    TsvFieldParse {
        block: String,
        row: usize,
        field: String,
        message: String,
    },
    #[error(
        "block {block:?}: row {row} field {field:?} holds a non-finite or out-of-range number; \
         it cannot be saved"
    )]
    NonFiniteField {
        block: String,
        row: usize,
        field: String,
    },
    #[error(
        "block {block:?}: row {row} field {field:?} is {nm} nm, beyond the range the file \
         can save; fix the value to open this file"
    )]
    CoordinateOutOfRange {
        block: String,
        row: usize,
        field: String,
        nm: i64,
    },
    /// A serde-written TOML table (manifest, stackup, zones, extras) holds
    /// NaN or infinity. `path` starts with the table: `manifest.thickness`.
    #[error("field {path:?} holds a non-finite number (NaN or infinity); it cannot be saved")]
    NonFiniteTomlField { path: String },
    #[error("TSV block {block:?}: TSV body is empty — at minimum a header row is required")]
    TsvEmpty { block: String },
    /// A table keyed by object uuid holds a key that is not one.
    #[error("[{table}] key {key:?} is not a uuid; fix or remove the entry to open this file")]
    KeyNotAUuid { table: &'static str, key: String },
}

impl From<crate::numeric::TomlFiniteError> for FormatError {
    fn from(e: crate::numeric::TomlFiniteError) -> Self {
        use crate::numeric::TomlFiniteError as E;
        match e {
            E::Toml(e) => Self::TomlDeserialize(e),
            E::NonFinite { path } => Self::NonFiniteNumber { path },
        }
    }
}

// ---------------------------------------------------------------------------
// SnxTable trait — manual row schemas (no derive macro for simplicity).
// ---------------------------------------------------------------------------

/// Name the block and row of a [`NonFiniteField`] refusal.
fn non_finite_error(block: &str, row: usize, e: NonFiniteField) -> FormatError {
    FormatError::NonFiniteField {
        block: block.to_string(),
        row,
        field: e.0.to_string(),
    }
}

/// Translate every item of `items` to its TSV row, failing on the first
/// value the wire format cannot hold.
fn build_rows<T, R>(
    block: &str,
    items: &[T],
    to_row: impl Fn(&T) -> Result<R, NonFiniteField>,
) -> Result<Vec<R>, FormatError> {
    items
        .iter()
        .enumerate()
        .map(|(i, item)| to_row(item).map_err(|e| non_finite_error(block, i, e)))
        .collect()
}

/// A row schema for TSV bulk blocks.
///
/// Implementors describe the TSV column order, how to render an
/// in-memory row to its column-cell strings, and how to parse a vector
/// of cell `&str` slices back into a row.
pub trait SnxTable: Sized {
    /// Static column ordering — what gets emitted as the TSV header
    /// row and what `from_row` expects to receive back.
    fn columns() -> &'static [&'static str];

    /// Emit one cell per declared column. Length must equal
    /// [`SnxTable::columns`]. Empty cells use `""`. A non-finite number
    /// is refused with the field's name (see [`FormatError::NonFiniteField`]).
    fn to_row(&self) -> Result<Vec<String>, NonFiniteField>;

    /// Parse a row of the known cells, already ordered as [`SnxTable::columns`].
    /// Implementations report parse failures via [`FormatError::TsvFieldParse`].
    fn from_row(values: &[&str], block: &str, row: usize) -> Result<Self, FormatError>;

    /// Foreign cells this row carried (see [`UnknownColumns`]).
    fn unknown_columns(&self) -> &UnknownColumns;

    /// Attach the foreign cells captured by `parse_tsv_block`.
    fn with_unknown_columns(self, columns: UnknownColumns) -> Self;
}

// ---------------------------------------------------------------------------
// .snxsch — schematic file
// ---------------------------------------------------------------------------

/// On-disk representation of a `.snxsch` file.
///
/// Internally constructed from a [`SchematicSheet`] via
/// [`SnxSchematic::new`] (which decomposes the sheet into bulk TSV
/// rows + an extras-TOML auxiliary table that captures every field
/// the row schema doesn't cover) and rebuilt via [`SnxSchematic::parse`]
/// (which round-trips back to a fully-populated [`SchematicSheet`]).
///
/// Callers that just want the in-memory sheet read `self.sheet`.
#[derive(Debug, Clone)]
pub struct SnxSchematic {
    pub format: String,
    /// The reconstituted in-memory sheet. This is what callers
    /// consume; the TOML+TSV decomposition only matters at the disk
    /// boundary.
    pub sheet: SchematicSheet,
}

/// `toml::from_str` that also refuses `nan` / `inf` (#924).
fn parse_finite<T: serde::de::DeserializeOwned>(input: &str) -> Result<T, FormatError> {
    Ok(crate::numeric::parse_toml_finite(input)?)
}

impl SnxSchematic {
    /// Wrap a `SchematicSheet` for serialisation as the current format version.
    pub fn new(sheet: SchematicSheet) -> Self {
        Self {
            format: SNXSCH_FORMAT_V1.to_string(),
            sheet,
        }
    }

    /// True when the file was written by a newer minor version than this
    /// build knows: it loaded for viewing but `write_string` refuses to
    /// save it (unknown content would be lost); the caller should warn.
    pub fn is_from_newer_minor(&self) -> bool {
        SNXSCH_VERSION.is_newer_minor(&self.format)
            || self.sheet.unknown.newer_minor_source.is_some()
    }

    /// Serialise to a TOML+TSV string for writing to disk, the bodies
    /// embedded (a `snxsch/1.6` sheet never hydrated is written as read).
    pub fn write_string(&self) -> Result<String, FormatError> {
        self.write_with(body_storage::as_read(&self.sheet))
    }

    /// [`Self::write_string`] with the bodies stored as `storage` says (#2212).
    pub fn write_string_as(&self, storage: BodyStorage<'_>) -> Result<String, FormatError> {
        self.write_with(body_storage::plan(&self.sheet, storage)?)
    }

    fn write_with(&self, bodies: body_storage::BodyWrite<'_>) -> Result<String, FormatError> {
        SNXSCH_VERSION.refuse_save(&self.format)?;
        if let Some(src) = &self.sheet.unknown.newer_minor_source {
            SNXSCH_VERSION.refuse_save(src)?;
        }
        let mut out = String::new();

        // Manifest header — emit as a small TOML document.
        let manifest = SchManifest {
            format: bodies.token(&self.sheet).to_string(),
            body_table: bodies.pointer(),
            schematic_id: self.sheet.uuid,
            version: self.sheet.version,
            generator: self.sheet.generator.clone(),
            generator_version: self.sheet.generator_version.clone(),
            paper_size: self.sheet.paper_size.clone(),
            root_sheet_page: self.sheet.root_sheet_page.clone(),
            unknown: bodies.manifest_unknown(&self.sheet),
        };
        finite_toml::ensure_finite_manifest(&manifest)?;
        out.push_str(&toml::to_string_pretty(&manifest)?);
        out.push('\n');

        // Bulk TSV blocks. Each is `[sheets.<entity>]` with a single
        // `content` key holding a literal multi-line string.
        let component_rows = build_rows("sheets.components", &self.sheet.symbols, symbol_to_row)?;
        let wire_rows = build_rows("sheets.wires", &self.sheet.wires, wire_to_row)?;
        let junction_rows = build_rows("sheets.junctions", &self.sheet.junctions, junction_to_row)?;
        let label_rows = build_rows("sheets.labels", &self.sheet.labels, label_to_row)?;

        write_tsv_section(&mut out, "sheets.components", &component_rows)?;
        write_tsv_section(&mut out, "sheets.wires", &wire_rows)?;
        write_tsv_section(&mut out, "sheets.junctions", &junction_rows)?;
        write_tsv_section(&mut out, "sheets.labels", &label_rows)?;

        // Foreign `[sheets.*]` content a newer build wrote (#1829).
        if !self.sheet.unknown.sheets.is_empty() {
            #[derive(Serialize)]
            struct SheetsUnknown<'a> {
                sheets: &'a UnknownFields,
            }
            let wrapper = SheetsUnknown {
                sheets: &self.sheet.unknown.sheets,
            };
            finite_toml::ensure_finite(&wrapper)?;
            out.push('\n');
            out.push_str(&toml::to_string_pretty(&wrapper)?);
        }

        // Extras: auxiliary TOML tables for fields the bulk row
        // doesn't carry. Wrap the whole extras tree in a single
        // serializable struct so toml::to_string_pretty emits the
        // correct nested-table headers (`[extras.symbols.<uuid>]`,
        // `[extras.symbols.<uuid>.fields]`, `[extras.sheet]`, …).
        // Hand-rolled per-section serialization breaks here because
        // the inner HashMaps render as their own `[fields]` sub-
        // tables which would attach to the wrong parent path.
        let symbols_extras: BTreeMap<String, SymbolExtras> = self
            .sheet
            .symbols
            .iter()
            .map(|s| (s.uuid.to_string(), bodies.symbol_extras(&self.sheet, s)))
            .filter(|(_, e)| !e.is_default())
            .collect();

        let junctions_extras: BTreeMap<String, JunctionExtras> = self
            .sheet
            .junctions
            .iter()
            .map(|j| (j.uuid.to_string(), JunctionExtras::from_junction(j)))
            .filter(|(_, e)| !e.is_default())
            .collect();

        let sheet_extras = bodies.sheet_extras(&self.sheet);
        let sheet_extras_opt = if sheet_extras.is_default() {
            None
        } else {
            Some(sheet_extras)
        };

        let extras_root = &self.sheet.unknown.extras_root;
        if !symbols_extras.is_empty()
            || !junctions_extras.is_empty()
            || sheet_extras_opt.is_some()
            || !extras_root.is_empty()
        {
            #[derive(Serialize)]
            struct ExtrasWrapper<'a> {
                extras: ExtrasInner<'a>,
            }
            #[derive(Serialize)]
            struct ExtrasInner<'a> {
                #[serde(skip_serializing_if = "BTreeMap::is_empty")]
                symbols: BTreeMap<String, SymbolExtras>,
                #[serde(skip_serializing_if = "BTreeMap::is_empty")]
                junctions: BTreeMap<String, JunctionExtras>,
                #[serde(skip_serializing_if = "Option::is_none")]
                sheet: Option<SheetExtras>,
                #[serde(flatten)]
                unknown: &'a UnknownFields,
            }
            let wrapper = ExtrasWrapper {
                extras: ExtrasInner {
                    symbols: symbols_extras,
                    junctions: junctions_extras,
                    sheet: sheet_extras_opt,
                    unknown: extras_root,
                },
            };
            finite_toml::ensure_finite(&wrapper)?;
            let body = toml::to_string_pretty(&wrapper)?;
            out.push('\n');
            out.push_str(&body);
        }

        Ok(out)
    }

    /// Parse a TOML+TSV string from disk.
    pub fn parse(input: &str) -> Result<Self, FormatError> {
        // Stage 1: deserialise the document into the raw envelope —
        // manifest header + bulk blocks + extras.
        let raw: SchRaw = parse_finite(input)?;

        let format = SNXSCH_VERSION.read(raw.format.as_deref())?;

        // Stage 2: parse each TSV block into adapter rows.
        let component_rows =
            parse_optional_block::<SchComponentRow>("sheets.components", raw.sheets.components)?;
        let wire_rows = parse_optional_block::<SchWireRow>("sheets.wires", raw.sheets.wires)?;
        let junction_rows =
            parse_optional_block::<SchJunctionRow>("sheets.junctions", raw.sheets.junctions)?;
        let label_rows = parse_optional_block::<SchLabelRow>("sheets.labels", raw.sheets.labels)?;

        // Stage 3: rebuild the SchematicSheet from rows + extras.
        let extras = raw.extras.unwrap_or_default();
        let sheet_extras = extras.sheet.unwrap_or_default();
        let symbols = component_rows
            .into_iter()
            .map(|row| {
                let key = row.uuid.to_string();
                let extra = extras.symbols.get(&key).cloned().unwrap_or_default();
                row_to_symbol(row, extra)
            })
            .collect();
        let wires = wire_rows.into_iter().map(row_to_wire).collect::<Vec<_>>();
        let junctions = junction_rows
            .into_iter()
            .map(|row| {
                let key = row.uuid.to_string();
                let extra = extras.junctions.get(&key).cloned().unwrap_or_default();
                row_to_junction(row, extra)
            })
            .collect();
        let labels = label_rows.into_iter().map(row_to_label).collect();

        let net_colors = sheet_extras.parsed_net_colors();
        let drawing_placements = image_rows::with_placements(
            sheet_extras.parsed_drawing_placements(),
            &sheet_extras.images,
        );
        // Ids naming an object that is gone match nothing and are dropped.
        let locked_objects: std::collections::HashSet<&str> = sheet_extras
            .locked_objects
            .iter()
            .map(String::as_str)
            .collect();
        let (text_extents, dropped_extents) =
            text_extents_extras::decode(&sheet_extras.text_extents);
        if dropped_extents > 0 {
            tracing::warn!(
                target: "signex::format",
                "{dropped_extents} stored text width(s) could not be read and were dropped; \
                 they are measured again on the next save"
            );
        }
        let entry_types =
            refinement_extras::entry_types_from_read(sheet_extras.harness_entry_types)?;
        let (note_formats, unread_note_formats) =
            note_format_extras::decode(sheet_extras.note_formats);
        let (note_layouts, unread_note_layouts) =
            note_layout_extras::decode(sheet_extras.note_layouts);
        let mut sheet = SchematicSheet {
            uuid: raw.schematic_id,
            version: raw.version,
            generator: raw.generator,
            generator_version: raw.generator_version,
            paper_size: raw.paper_size,
            font_family: sheet_extras.font_family,
            root_sheet_page: raw.root_sheet_page,
            symbols,
            wires,
            junctions,
            labels,
            child_sheets: sheet_extras.child_sheets,
            no_connects: sheet_extras.no_connects,
            text_notes: sheet_extras
                .text_notes
                .into_iter()
                .map(|mut note| {
                    // Entries naming a note that is gone match nothing and
                    // are dropped here.
                    note.font_family = sheet_extras
                        .note_font_families
                        .get(&note.uuid.to_string())
                        .cloned()
                        .or(note.font_family);
                    note.locked = locked_objects.contains(note.uuid.to_string().as_str());
                    note.format = note_formats
                        .get(&note.uuid.to_string())
                        .copied()
                        .unwrap_or_default();
                    note.rich = note_layouts
                        .get(&note.uuid.to_string())
                        .copied()
                        .unwrap_or_default();
                    note
                })
                .collect(),
            buses: sheet_extras.buses,
            bus_entries: sheet_extras.bus_entries,
            drawings: sheet_extras
                .drawings
                .into_iter()
                .map(|mut drawing| {
                    drawing
                        .set_locked(locked_objects.contains(drawing.uuid().to_string().as_str()));
                    drawing
                })
                .chain(image_rows::drawings(sheet_extras.images))
                .collect(),
            no_erc_directives: sheet_extras.no_erc_directives,
            directives: sheet_extras.directives,
            harness: crate::schematic::SheetHarness {
                connectors: sheet_extras.harness_connectors,
                wires: sheet_extras.harness_wires,
                entry_types,
            },
            unions: sheet_extras.unions,
            title_block: sheet_extras.title_block.into_iter().collect(),
            variables: sheet_extras.variables,
            lib_symbols: sheet_extras.lib_symbols.into_iter().collect(),
            text_widths: Default::default(),
            text_extents,
            net_colors,
            drawing_placements,
            frame: sheet_extras.frame.settings,
            page: sheet_extras.page.settings,
            unknown: SheetUnknown {
                manifest: raw.unknown,
                extras: {
                    let mut extras = sheet_extras.unknown;
                    if let Some(raw) = sheet_extras.page.not_a_table {
                        extras.insert_value("page", raw);
                    }
                    extras
                },
                frame: sheet_extras.frame.unknown,
                page: sheet_extras.page.unknown,
                sheets: raw.sheets.unknown,
                extras_root: extras.unknown,
                newer_minor_source: SNXSCH_VERSION
                    .is_newer_minor(&format)
                    .then(|| format.clone()),
                load_repairs: Vec::new(),
                source_hash: None,
                bodies_pending: false,
                body_table: None,
                note_formats: unread_note_formats,
                note_layouts: unread_note_layouts,
            },
        };
        body_storage::on_read(&mut sheet, &format, raw.body_table);
        sheet.upgrade_unversioned_bodies();
        // A 1.6 sheet's bodies are in its project: they dangle until hydrated.
        let body_repairs = if sheet.unknown.bodies_pending {
            Vec::new()
        } else {
            sheet.repair_dangling_body_refs()
        };
        sheet.unknown.load_repairs = uuid_repair::repair_duplicate_uuids(&mut sheet);
        sheet.unknown.load_repairs.splice(0..0, body_repairs);
        let dangling = refinement_extras::drop_dangling_references(&mut sheet);
        sheet.unknown.load_repairs.extend(dangling);
        let size_repairs = text_size_repair::clamp_oversize_text(&mut sheet);
        sheet.unknown.load_repairs.extend(size_repairs);
        sheet
            .unknown
            .load_repairs
            .extend(wire_color_repair::unreadable_wire_colors(&sheet));

        Ok(SnxSchematic { format, sheet })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SchManifest {
    format: String,
    schematic_id: Uuid,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    generator: String,
    #[serde(default)]
    generator_version: String,
    #[serde(default)]
    paper_size: String,
    #[serde(default)]
    root_sheet_page: String,
    /// The `.snxprj` holding a `snxsch/1.6` sheet's bodies (#2212).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body_table: Option<String>,
    /// Foreign manifest keys, re-emitted verbatim (see [`UnknownFields`]).
    #[serde(flatten)]
    unknown: UnknownFields,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct TsvBody {
    content: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct SchSheetsRaw {
    #[serde(default)]
    components: Option<TsvBody>,
    #[serde(default)]
    wires: Option<TsvBody>,
    #[serde(default)]
    junctions: Option<TsvBody>,
    #[serde(default)]
    labels: Option<TsvBody>,
    /// Foreign keys and tables under `[sheets]` (#1829).
    #[serde(flatten)]
    unknown: UnknownFields,
}

#[derive(Debug, Clone, Deserialize)]
struct SchRaw {
    #[serde(default)]
    format: Option<String>,
    schematic_id: Uuid,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    generator: String,
    #[serde(default)]
    generator_version: String,
    #[serde(default)]
    paper_size: String,
    #[serde(default)]
    root_sheet_page: String,
    #[serde(default)]
    body_table: Option<String>,
    #[serde(default)]
    sheets: SchSheetsRaw,
    #[serde(default)]
    extras: Option<SchExtrasRaw>,
    /// Foreign manifest keys; carried onto the sheet so they survive
    /// the codec wrapper being discarded.
    #[serde(flatten)]
    unknown: UnknownFields,
}

// ---------------------------------------------------------------------------
// .snxpcb — PCB file
// ---------------------------------------------------------------------------

/// On-disk representation of a `.snxpcb` file.
///
/// Same shape as [`SnxSchematic`]: TOML manifest at the top, bulk
/// TSV blocks for footprints / pads / tracks / vias, regular TOML
/// for hierarchical or rare-field data (zone polygons, the stackup,
/// custom properties).
#[derive(Debug, Clone)]
pub struct SnxPcb {
    pub format: String,
    pub board: PcbBoard,
}

impl SnxPcb {
    /// Wrap a `PcbBoard` for serialisation as the current format version.
    pub fn new(board: PcbBoard) -> Self {
        Self {
            format: SNXPCB_FORMAT_V1.to_string(),
            board,
        }
    }

    /// True when the file was written by a newer minor version than this
    /// build knows, or carries the rooms token: it loaded for viewing but
    /// `write_string` refuses to save it (unknown content would be lost);
    /// the caller should warn.
    pub fn is_from_newer_minor(&self) -> bool {
        snxpcb_opens_read_only(&self.format)
    }

    /// Serialise to a TOML+TSV string for writing to disk.
    pub fn write_string(&self) -> Result<String, FormatError> {
        snxpcb_refuse_save(&self.format)?;
        if let Some(src) = &self.board.unknown.newer_minor_source {
            snxpcb_refuse_save(src)?;
        }
        pcb_footprints::check_unique_footprint_uuids(&self.board.footprints)?;
        let mut out = String::new();

        // Manifest header.
        let manifest = PcbManifest {
            format: snxpcb_token(&self.board).to_string(),
            pcb_id: self.board.uuid,
            version: self.board.version,
            generator: self.board.generator.clone(),
            thickness: self.board.thickness,
            unknown: self.board.unknown.manifest.clone(),
        };
        finite_toml::ensure_finite_manifest(&manifest)?;
        out.push_str(&toml::to_string_pretty(&manifest)?);
        out.push('\n');

        // Stackup + setup + nets — emitted as one nested wrapper so
        // toml's serializer produces the correct `[stackup]`/`[nets]`
        // headers and any inner sub-tables (PcbSetup) attach to the
        // right parent path.
        // A section holding only foreign keys is still emitted, with its
        // known members empty, so those keys are not lost.
        let keep_stackup = !self.board.layers.is_empty()
            || self.board.setup.is_some()
            || self.board.stackup.is_some()
            || !self.board.unknown.stackup.is_empty()
            || !self.board.unknown.stackup_display_names.is_empty();
        let keep_nets = !self.board.nets.is_empty() || !self.board.unknown.nets.is_empty();
        if keep_stackup || keep_nets {
            #[derive(Serialize)]
            struct StackupWrapper<'a> {
                #[serde(skip_serializing_if = "Option::is_none")]
                stackup: Option<stackup::StackBlock<'a>>,
                #[serde(skip_serializing_if = "Option::is_none")]
                nets: Option<NetsBlock<'a>>,
            }
            #[derive(Serialize)]
            struct NetsBlock<'a> {
                entries: &'a [crate::pcb::NetDef],
                #[serde(flatten)]
                unknown: &'a UnknownFields,
            }
            let stackup = keep_stackup.then(|| stackup::block(&self.board));
            let nets = keep_nets.then(|| NetsBlock {
                entries: &self.board.nets,
                unknown: &self.board.unknown.nets,
            });
            out.push('\n');
            let wrapper = StackupWrapper { stackup, nets };
            finite_toml::ensure_finite(&wrapper)?;
            out.push_str(&toml::to_string_pretty(&wrapper)?);
        }

        // TSV blocks: footprints, pads, tracks, vias.
        let footprint_rows = self
            .board
            .footprints
            .iter()
            .enumerate()
            .map(|(row, fp)| footprint_to_row(fp).map_err(|e| e.at("footprints", row)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut pad_rows: Vec<PcbPadRow> = Vec::new();
        for fp in &self.board.footprints {
            for pad in &fp.pads {
                let row = pad_to_row(pad, &fp.uuid.to_string())
                    .map_err(|e| non_finite_error("pads", pad_rows.len(), e))?;
                pad_rows.push(row);
            }
        }
        let track_rows = build_rows("tracks", &self.board.segments, track_to_row)?;
        let via_rows = build_rows("vias", &self.board.vias, via_to_row)?;

        write_tsv_section(&mut out, "footprints", &footprint_rows)?;
        write_tsv_section(&mut out, "pads", &pad_rows)?;
        write_tsv_section(&mut out, "tracks", &track_rows)?;
        write_tsv_section(&mut out, "vias", &via_rows)?;

        // Zones — full struct array (each zone serialises naturally
        // under `[[zones]]` with its own uuid scalar); the pour cutouts
        // (#2871) in their own `[[pour_cutouts]]` array.
        let zones = pour_cutouts::zones_of(&self.board);
        if !zones.is_empty() {
            #[derive(Serialize)]
            struct ZonesWrapper<'a> {
                zones: Vec<&'a Zone>,
            }
            out.push('\n');
            let wrapper = ZonesWrapper { zones };
            finite_toml::ensure_finite(&wrapper)?;
            out.push_str(&toml::to_string_pretty(&wrapper)?);
        }
        pour_cutouts::write(&mut out, &self.board)?;

        // The board sketch (#2234): absent for a board without one.
        board_sketch::write(&mut out, &self.board)?;
        board_options::write(&mut out, &self.board)?;
        board_free::write(&mut out, &self.board)?;
        pcb_rooms::write(&mut out, &self.board)?;

        // Footprint extras / pad extras / board extras — wrap in a
        // single `[extras]` tree so toml's serializer produces the
        // correct nested-table headers.
        let extras = PcbExtras::from_board(&self.board);
        let footprints = extras.footprints;
        let pads = extras.pads;
        let board_extras = if extras.outline.is_empty()
            && extras.graphics.is_empty()
            && extras.texts.is_empty()
            && self.board.unknown.extras.is_empty()
        {
            None
        } else {
            Some(BoardExtras {
                outline: extras.outline,
                graphics: extras.graphics,
                texts: extras.texts,
                unknown: self.board.unknown.extras.clone(),
            })
        };
        let extras_root = &self.board.unknown.extras_root;
        if !footprints.is_empty()
            || !pads.is_empty()
            || board_extras.is_some()
            || !extras_root.is_empty()
        {
            #[derive(Serialize)]
            struct ExtrasWrapper<'a> {
                extras: ExtrasInner<'a>,
            }
            #[derive(Serialize)]
            struct ExtrasInner<'a> {
                #[serde(skip_serializing_if = "BTreeMap::is_empty")]
                footprints: BTreeMap<String, FootprintExtras>,
                #[serde(skip_serializing_if = "BTreeMap::is_empty")]
                pads: BTreeMap<String, PadExtras>,
                #[serde(skip_serializing_if = "Option::is_none")]
                board: Option<BoardExtras>,
                #[serde(flatten)]
                unknown: &'a UnknownFields,
            }
            out.push('\n');
            let wrapper = ExtrasWrapper {
                extras: ExtrasInner {
                    footprints,
                    pads,
                    board: board_extras,
                    unknown: extras_root,
                },
            };
            finite_toml::ensure_finite(&wrapper)?;
            out.push_str(&toml::to_string_pretty(&wrapper)?);
        }

        Ok(out)
    }

    /// Parse a TOML+TSV string from disk.
    pub fn parse(input: &str) -> Result<Self, FormatError> {
        let raw: PcbRaw = parse_finite(input)?;

        let format = snxpcb_read(raw.format.as_deref())?;

        let footprint_rows = parse_optional_block::<PcbFootprintRow>("footprints", raw.footprints)?;
        let pad_rows = parse_optional_block::<PcbPadRow>("pads", raw.pads)?;
        let track_rows = parse_optional_block::<PcbTrackRow>("tracks", raw.tracks)?;
        let via_rows = parse_optional_block::<PcbViaRow>("vias", raw.vias)?;

        // Reconstruct footprints with their pads. Group pads by ref.
        let extras = raw.extras.unwrap_or_default();
        let board_extras = extras.board.unwrap_or_default();

        let footprints = pcb_footprints::assemble_footprints(
            footprint_rows,
            pad_rows,
            &extras.footprints,
            &extras.pads,
        )?;

        let segments = rows_to_tracks(track_rows)?;
        let vias = rows_to_vias(via_rows)?;

        // Reconstitute zones from `[[zones]]` array.
        let mut zones = raw.zones.unwrap_or_default();
        zones.extend(pour_cutouts::read(raw.pour_cutouts));

        // Stackup → layers list (rebuild LayerDef with synthetic ids).
        let mut stackup_display_names = UnknownFields::default();
        let mut stack = None;
        let (layers, setup, stackup_unknown) = match raw.stackup {
            Some(s) => {
                let read = stackup::read(s, raw.thickness)?;
                stackup_display_names = read.display_names;
                stack = read.stackup;
                (read.layers, read.setup, read.unknown)
            }
            None => (Vec::new(), None, UnknownFields::default()),
        };

        let (nets, nets_unknown) = match raw.nets {
            Some(n) => (n.entries, n.unknown),
            None => (Vec::new(), UnknownFields::default()),
        };

        let (sketch, board_sketch_unknown) = board_sketch::read(raw.board_sketch)?;

        let mut board = PcbBoard {
            uuid: raw.pcb_id,
            version: raw.version,
            generator: raw.generator,
            thickness: raw.thickness,
            outline: board_extras.outline,
            layers,
            setup,
            nets,
            footprints,
            segments,
            vias,
            zones,
            graphics: board_extras.graphics,
            texts: board_extras.texts,
            free: board_free::read(raw.free)?,
            sketch,
            stackup: stack,
            rooms: pcb_rooms::read(raw.rooms)?,
            options: board_options::read(raw.board_options)?,
            unknown: BoardUnknown {
                manifest: raw.unknown,
                stackup: stackup_unknown,
                stackup_display_names,
                nets: nets_unknown,
                extras: board_extras.unknown,
                extras_root: extras.unknown,
                board_sketch: board_sketch_unknown,
                newer_minor_source: snxpcb_opens_read_only(&format).then(|| format.clone()),
                load_repairs: Vec::new(),
            },
        };
        board.unknown.load_repairs = pcb_uuid_repair::repair_duplicate_uuids(&mut board);

        Ok(SnxPcb { format, board })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PcbManifest {
    format: String,
    pcb_id: Uuid,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    generator: String,
    #[serde(default)]
    thickness: f64,
    /// Foreign manifest keys, re-emitted verbatim (see [`UnknownFields`]).
    #[serde(flatten)]
    unknown: UnknownFields,
}

#[derive(Debug, Clone, Deserialize)]
struct PcbRaw {
    #[serde(default)]
    format: Option<String>,
    pcb_id: Uuid,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    generator: String,
    #[serde(default)]
    thickness: f64,
    #[serde(default)]
    stackup: Option<stackup::StackRaw>,
    #[serde(default)]
    nets: Option<NetsRaw>,
    #[serde(default)]
    footprints: Option<TsvBody>,
    #[serde(default)]
    pads: Option<TsvBody>,
    #[serde(default)]
    tracks: Option<TsvBody>,
    #[serde(default)]
    vias: Option<TsvBody>,
    #[serde(default)]
    zones: Option<Vec<Zone>>,
    /// Pour cutouts (#2871), `format::pour_cutouts`.
    #[serde(default)]
    pour_cutouts: Option<Vec<Zone>>,
    #[serde(default)]
    extras: Option<PcbExtrasRaw>,
    #[serde(default)]
    board_sketch: Option<board_sketch::BoardSketchRaw>,
    #[serde(default)]
    board_options: Option<board_options::BoardOptionsRaw>,
    #[serde(default)]
    free: Option<board_free::FreeRaw>,
    /// Rooms (#2457), `format::pcb_rooms`.
    #[serde(default)]
    rooms: Option<Vec<pcb_rooms::RoomRaw>>,
    /// Foreign manifest keys; carried onto the board so they survive
    /// the codec wrapper being discarded.
    #[serde(flatten)]
    unknown: UnknownFields,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct NetsRaw {
    #[serde(default)]
    entries: Vec<crate::pcb::NetDef>,
    /// Foreign keys inside `[nets]`.
    #[serde(flatten)]
    unknown: UnknownFields,
}
