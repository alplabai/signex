//! Reusable geometry primitives — `Symbol`, `Footprint`, `SimModel`.
//!
//! Per `v0.9-refactor-2-plan.md` §2, primitives are addressed by
//! `(library_id, uuid)` tuples (a [`PrimitiveRef`]) and bound onto `Component`
//! revisions. Two MPNs sharing a SOIC-8 footprint reference the same
//! `Footprint` primitive — they don't carry their own copy.
//!
//! Module layout matches the plan:
//! - [`Symbol`] / [`SymbolPin`] / [`PinDirection`] / [`PinOrientation`]
//!   in [`symbol`]
//! - [`Footprint`] / [`Pad`] / [`PadKind`] / [`PadShape`] / [`Body3D`] /
//!   [`BodyShape`] / [`StepAttachment`] / [`Drill`] / [`Polygon`] /
//!   [`FpGraphic`] in [`footprint`]
//! - [`SimModel`] / [`SimKind`] in [`sim`]
//! - [`PrimitiveRef`] in [`ref_`]

pub mod container_merge;
mod copy_for_library;
pub mod footprint;
mod literal_splice;
pub mod ref_;
pub mod sim;
pub mod symbol;
mod tsv_cell;

pub use container_merge::{ContainerMerge, DuplicatedUuid};
pub use copy_for_library::unique_copy_name;
pub use footprint::{
    Body3D, BodyShape, Drill, EmbeddedModel, EmbeddedModels, FOOTPRINT_FILE_VERSION, Footprint,
    FootprintFile, FootprintFileError, FpGraphic, FpGraphicKind, FpGrid, FpGridDisplay,
    FpLayerGraphic, LayerId, LoadRepair, MAX_MODEL_BYTES, MODEL_DEFLATE_LEVEL, MODEL_ENCODING,
    ModelError, ModelFault, MountStyle, Pad, PadKind, PadShape, Polygon, StepAttachment,
    StepFileRefusal, check_step_bytes, has_step_extension, refuse_size, step_model_hash,
    textconv_footprint_bytes, textconv_footprint_text,
};
pub use ref_::PrimitiveRef;
pub use sim::{SimFile, SimFileError, SimKind, SimModel};
pub use symbol::{
    BODY_ALTERNATE, BODY_COMMON, BODY_NORMAL, CHAIN_ARC_SAMPLES, CHAIN_ENDPOINT_EPSILON_MM,
    ChainError, ChainSegment, ComponentType, PinDirection, PinOrientation, PinSymbolKind,
    SYMBOL_FILE_VERSION, Symbol, SymbolFile, SymbolFileError, SymbolGraphic, SymbolGraphicKind,
    SymbolLoadRepair, SymbolPin, UnstorablePinText, chain_into_closed_contour,
    duplicate_pin_numbers, normalize_arc_endpoints_deg, symbol_picture_path,
};

/// Primitive wire-schema level. Bump it whenever a `Symbol`, `Footprint` or
/// `SimModel` field is added that an older build would drop on save. 1 is
/// the first level sent; builds before it send none, and their footprints
/// lack fields added since.
pub const PRIMITIVE_SCHEMA: u32 = 1;

/// Request header carrying the sender's [`PRIMITIVE_SCHEMA`] on a primitive
/// write.
pub const PRIMITIVE_SCHEMA_HEADER: &str = "x-signex-primitive-schema";

/// `code` in the error body of a primitive write refused for a schema
/// mismatch.
pub const PRIMITIVE_SCHEMA_REFUSED_CODE: &str = "primitive_schema_too_old";

/// Discriminator surfaced on `PrimitiveSummary` so a single `list_*` API can
/// describe heterogeneous primitive collections.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum PrimitiveKind {
    Symbol,
    Footprint,
    Sim,
}
