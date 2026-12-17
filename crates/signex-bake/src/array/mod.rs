//! Sketch-array expansion — bakes all three `ArrayKind` variants.
//!
//! Walks every `Array` and live mirror in the sketch and produces baked
//! [`signex_library::primitive::footprint::Pad`]s by re-using the
//! per-pad bake body from `crate::pad::bake_one_pad`. Every pattern, plain
//! or linked, places its instances through one walk (`links`, with each
//! array's own layout in `layout`); the Properties preview walks the same
//! counts and steps without a solve (`walk`).
//!
//! Cleanroom: derived from first principles + the Phase 4 expression
//! machinery. No third-party constraint-solver, footprint-generator,
//! or numerical-library source consulted.
//!
//! Numbering:
//! - `LinearIncrement { start, step }` — pad number =
//!   `start + i * step` rounded to integer.
//! - `BgaRowCol { .. }` on a 1D Linear — warns (BGA on Linear is not
//!   semantically meaningful) and falls back to a default 1-based
//!   `LinearIncrement`.
//! - `Explicit { names }` — uses `names[i]` if present; warns and
//!   falls back to `format!("{i}")` otherwise.

use std::collections::HashMap;

use signex_library::primitive::footprint::Pad as LibPad;
use signex_sketch::SketchError;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use crate::warning::{ArrayLabel, BakeWarning, CountField, PatternLabel, SourceKind, SourceName};

mod instance_at;
mod kind_switch;
#[cfg(test)]
mod kind_switch_tests;
mod layout;
mod links;
#[cfg(test)]
mod links_tests;
#[cfg(test)]
mod literal_context_tests;
mod number_mask;
mod numbering;
#[cfg(test)]
mod one_walk_tests;
mod overrides;
mod pass;
#[cfg(test)]
mod pass_tests;
mod place;
mod placements;
#[cfg(test)]
mod polar_tests;
mod preview;
#[cfg(test)]
mod silk_pattern_tests;
mod slots;
#[cfg(test)]
mod suppressed_numbers_tests;
mod suppressed_pads;
mod walk;

pub use instance_at::{instance_at, instance_position, instance_positions};
pub use kind_switch::{
    KindSwitchRefused, KindSwitched, KindTarget, POLAR_FULL_TURN, PatternKind, kind_switch_refusal,
    remove_unused_point, switch_pattern_kind,
};
pub use number_mask::{MaskPlaces, NumberMask, NumberMaskRefusal, number_mask_entries};
pub(crate) use pass::ArrayPass;
pub(crate) use placements::{
    InstanceBudget, PlacesRefused, SourcePlace, is_patterned, source_places,
};
pub use preview::{ArrayPreview, InstancePreview, preview_array};
pub use slots::{PatternSlot, pattern_slots};
pub use suppressed_pads::{
    SuppressedPads, drawn_suppressed_pads, is_pattern_of_pattern, number_indices, numbered_by,
    pads_changing_number,
};

/// How a bake warning names a pattern source: its kind and where it sits,
/// not its id (mockup row 179e, #2772).
fn source_name(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    source: signex_sketch::id::SketchEntityId,
) -> SourceName {
    use signex_sketch::entity::EntityKind;
    use signex_sketch::solver::state::point_xy;
    let Some(entity) = sketch.entities.iter().find(|e| e.id == source) else {
        return SourceName::Missing(source);
    };
    let (kind, at) = match entity.kind {
        EntityKind::Point { .. } => (SourceKind::Point, source),
        EntityKind::Line { start, .. } => (SourceKind::Line, start),
        EntityKind::Arc { center, .. } => (SourceKind::Arc, center),
        EntityKind::Circle { center, .. } => (SourceKind::Circle, center),
    };
    match point_xy(at, &solve.result.state, &solve.result.index, sketch) {
        Some((x, y)) => SourceName::At {
            kind,
            at: signex_types::pcb::Point { x, y },
        },
        None => SourceName::Unplaced(kind),
    }
}

/// The warning for a pattern whose source is neither a pad nor silk: a
/// footprint pattern repeats what its source bakes alone, and only a pad
/// and silk bake per entity (#3244).
fn not_pad_or_silk(
    pattern: PatternLabel,
    sketch: &SketchData,
    solve: &FullSolveOutput,
    source: signex_sketch::id::SketchEntityId,
) -> BakeWarning {
    BakeWarning::SourceNotPadOrSilk {
        pattern,
        name: source_name(sketch, solve, source),
    }
}

/// Most pad instances one array may expand to. Array counts come from
/// user / file expressions and the bake runs on the editor's update
/// thread, so an unbounded count (`=100000` by `=100000`) would freeze
/// and then exhaust memory. Real packages (a 40x40 BGA) sit far below it.
pub const MAX_ARRAY_INSTANCES: usize = 10_000;

/// Whether an array expanding to `instances` pads (`None` when the count
/// overflowed `usize`) stays within [`MAX_ARRAY_INSTANCES`]. Pushes a bake
/// warning and returns `false` when it does not, so the caller skips the
/// array.
fn within_instance_cap(
    label: ArrayLabel,
    source: signex_sketch::id::SketchEntityId,
    instances: Option<usize>,
    warnings: &mut Vec<BakeWarning>,
) -> bool {
    match instances {
        Some(n) if n <= MAX_ARRAY_INSTANCES => true,
        Some(n) => {
            warnings.push(BakeWarning::ArrayOverCap {
                label,
                source,
                instances: n,
                limit: MAX_ARRAY_INSTANCES,
            });
            false
        }
        None => {
            warnings.push(BakeWarning::ArrayCountOverflows {
                label,
                source,
                limit: MAX_ARRAY_INSTANCES,
            });
            false
        }
    }
}

/// Evaluate a count expression to a rounded integer, requiring a plain
/// number. A length or angle typed as a count (`5mm`, `90deg`) pushes a
/// bake warning and returns `None` so the caller skips the array, rather
/// than silently baking `value.round()` of a canonical mm / rad scalar.
fn eval_count(
    label: ArrayLabel,
    field: CountField,
    source: signex_sketch::id::SketchEntityId,
    ast: &signex_expr::ExprNode,
    ctx: &signex_sketch::expr::eval::EvalContext,
    warnings: &mut Vec<BakeWarning>,
) -> Result<Option<i64>, signex_sketch::SketchError> {
    let q = signex_sketch::expr::eval::eval(ast, ctx).map_err(signex_sketch::SketchError::Expr)?;
    if q.unit.family() != signex_expr::UnitFamily::Count {
        warnings.push(BakeWarning::ArrayCountNotANumber {
            label,
            source,
            field,
        });
        return Ok(None);
    }
    Ok(Some(q.value.round() as i64))
}

pub(crate) use links::bake_pattern;

/// Walk every [`signex_sketch::array::Array`] and live mirror and append
/// the pads they place to `out`.
pub fn bake_arrays(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_canonical: &HashMap<String, f64>,
    out: &mut Vec<LibPad>,
    warnings: &mut Vec<BakeWarning>,
) -> Result<(), SketchError> {
    let params_ast = crate::params::params_ast(&solve.param_units, params_canonical);
    let mut profiles = crate::pad_profile::PadProfiles::default();
    for array in &sketch.arrays {
        bake_pattern(
            array.id,
            sketch,
            solve,
            &params_ast,
            &mut profiles,
            out,
            warnings,
        )?;
    }
    links::bake_mirrors(sketch, solve, &params_ast, &mut profiles, out, warnings)?;
    Ok(())
}
