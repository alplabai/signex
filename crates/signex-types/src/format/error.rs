//! The error a `.snxsch` / `.snxpcb` read or write returns. Re-exported as
//! `format::FormatError`.

use thiserror::Error;

use super::unknown_columns;
use crate::format_version::FormatVersionError;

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
    /// Two objects whose `[extras.*]` table is keyed by uuid share one, so
    /// one's extras would be written over the other's (#3755, #3779).
    #[error("{}", repeated_uuid_message(kind, uuid, site))]
    RepeatedObjectUuid {
        kind: &'static str,
        uuid: String,
        site: RepeatedUuidSite,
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
    /// The `.snxsch` header names a sheet grid that is not above zero (#2874).
    #[error(
        "header key grid_mm is {grid_mm}; a sheet grid must be above zero, fix or remove the key to open this file"
    )]
    SheetGridNotPositive { grid_mm: f64 },
}

/// The document a [`FormatError::RepeatedObjectUuid`] refused to save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepeatedUuidSite {
    /// A sheet's symbols, junctions (#3755) or field texts.
    Sheet,
    /// A board's pads; `first` and `second` are the designators of the
    /// footprints that own the two pads (#3779).
    Board { first: String, second: String },
}

fn repeated_uuid_message(kind: &str, uuid: &str, site: &RepeatedUuidSite) -> String {
    match site {
        RepeatedUuidSite::Sheet if kind == super::load_repair::kind::FIELD_TEXT => format!(
            "two {kind}s share uuid {uuid}; an edit by that id could not tell them apart, so \
             the sheet was refused"
        ),
        RepeatedUuidSite::Sheet => format!(
            "two {kind}s share uuid {uuid}; their saved extras are keyed by it, so the sheet \
             was not saved"
        ),
        RepeatedUuidSite::Board { first, second } => format!(
            "two {kind}s share uuid {uuid} (on {first:?} and {second:?}); the board was not \
             saved because one {kind}'s drill shape and extra pad data would be lost. Delete \
             and re-place one of the two footprints, or undo the step that made them."
        ),
    }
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
