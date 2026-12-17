//! Sketch → footprint primitive bake pipeline.
//!
//! Phase 7 of the v0.13 sketch-mode plan. Lives in its own crate
//! (rather than inside `signex-sketch` or `signex-library`) so we can
//! depend on both without a circular dependency: `signex-library`
//! depends on `signex-sketch` for `SketchData`, and this crate
//! depends on both to produce `signex-library::Pad` from
//! `signex_sketch` data.
//!
//! Cleanroom: derived from first principles + the Phase 4 expression
//! machinery. No third-party constraint-solver, footprint-generator,
//! or numerical-library source consulted.

pub mod array;
pub mod board;
pub mod body3d;
pub mod closed_profiles;
pub mod courtyard;
pub mod cutout;
mod eval_util;
pub mod generated;
pub mod keepout;
pub mod layer_label;
pub mod mask;
pub mod open_ends;
pub mod pad;
pub mod pad_profile;
pub(crate) mod params;
mod pass_counts;
pub mod pour;
pub mod profile;
pub mod renumber;
pub mod silk;
pub mod silk_ownership;
pub mod traced_loops;
pub mod vscore;
pub mod warning;

pub use array::{
    PatternSlot, bake_arrays, instance_at, instance_position, instance_positions, pattern_slots,
};
pub use board::{BoardBakeError, OutlineChecks, bake_board, outline_checks};
pub use body3d::bake_body3d;
pub use courtyard::bake_courtyard;
pub use cutout::bake_cutouts;
pub use generated::{bake_generated, body_extent, pin_one_dot_is_missing};
pub use keepout::bake_keepouts;
pub use mask::{bake_mask_excludes, bake_mask_openings, bake_paste_apertures};
pub use pad::{bake_pads, bake_pads_and_arrays};
pub use pad_profile::{BakesAs, bakes_as};
pub use pour::bake_pours;
pub use profile::{ARC_SAMPLES, TraceError, TraceResult, trace_closed_profile};
pub use silk::bake_silk;
pub use silk_ownership::{
    LegacySilk, SilkRemap, SilkRemaps, has_baked_silk, merge_silk_layer,
    needs_legacy_silk_recovery, recover_legacy_silk, settle_baked_silk,
};
pub use traced_loops::TracedLoops;
pub use vscore::bake_v_scores;
pub use warning::BakeWarning;
