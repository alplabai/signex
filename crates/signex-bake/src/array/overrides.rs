//! Baking the instances of a pattern or mirror, each with its own
//! per-instance pad override (mockup row 192, item D1), if it has one,
//! applied to the source pad before the pad bake, so only that instance
//! changes.

use std::borrow::Cow;
use std::collections::BTreeMap;

use signex_expr::ExprNode;
use signex_library::primitive::footprint::Pad as LibPad;
use signex_sketch::SketchError;
use signex_sketch::attr::PadAttr;
use signex_sketch::expr::eval::EvalContext;
use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use super::links::{Basis, Expansion, Instance};
use super::numbering::{derive_pad_number, derive_pad_number_2d, derive_swept_pad_number};
use super::suppressed_pads::closed_up_ranks;
use crate::pad::bake_one_pad;
use crate::pad_profile::{PadProfiles, refuses_profile};
use signex_sketch::array::{NumberingScheme, SuppressedPads};

/// The pad an instance bakes from: `source` with the instance's override,
/// if it has one, written over it.
pub(crate) fn attr_for<'p>(
    sketch: &SketchData,
    instance: &Instance,
    source: &'p PadAttr,
) -> Cow<'p, PadAttr> {
    let (array, i, j) = instance.key;
    match sketch.override_for(array, i, j) {
        Some(o) => {
            let mut attr = source.clone();
            o.apply_to(&mut attr);
            Cow::Owned(attr)
        }
        None => Cow::Borrowed(source),
    }
}

/// The number of the instance at `flat` in `basis`.
fn number_at(
    basis: &Basis<'_>,
    flat: u64,
    ctx: &mut EvalContext,
    warnings: &mut Vec<crate::warning::BakeWarning>,
    source: SketchEntityId,
) -> String {
    let flat = usize::try_from(flat).unwrap_or(usize::MAX);
    match basis.nx {
        Some(nx) if nx > 0 => derive_swept_pad_number(
            basis.numbering,
            flat % nx,
            flat / nx,
            nx,
            basis.ny,
            ctx,
            warnings,
            source,
        ),
        _ => derive_pad_number(basis.numbering, flat, ctx, warnings, source),
    }
}

/// The place of the instance at `flat` in the order `basis` counts in: the
/// grid's sweep applied under Increment, else `flat` itself.
fn place_of(basis: &Basis<'_>, flat: u64) -> usize {
    let flat = usize::try_from(flat).unwrap_or(usize::MAX);
    match (basis.numbering, basis.nx, basis.ny) {
        (NumberingScheme::LinearIncrement { sweep, .. }, Some(nx), Some(ny)) if nx > 0 => {
            sweep.sequence(flat % nx, flat / nx, nx, ny)
        }
        _ => flat,
    }
}

/// The scheme's number at `place` of the numbering's order.
fn number_at_place(
    basis: &Basis<'_>,
    place: usize,
    ctx: &mut EvalContext,
    warnings: &mut Vec<crate::warning::BakeWarning>,
    source: SketchEntityId,
) -> String {
    match basis.nx {
        Some(nx) if nx > 0 => derive_pad_number_2d(
            basis.numbering,
            place % nx,
            place / nx,
            nx,
            ctx,
            warnings,
            source,
        ),
        _ => derive_pad_number(basis.numbering, place, ctx, warnings, source),
    }
}

/// The pad a pattern repeats: its entity, its attributes and where the
/// solve puts it.
pub(crate) struct SourcePad<'p> {
    pub id: SketchEntityId,
    pub pad: &'p PadAttr,
    pub at: (f64, f64),
}

/// Bake every instance `expansion` places itself (its `own` ones) from the
/// pad `source`, into `out`. An instance's profile comes from `profiles`,
/// so instances that share an outline trace it once.
#[expect(
    clippy::too_many_arguments,
    reason = "8 arguments: the bake's inputs and outputs are passed positionally, as `bake_pattern` hands them on"
)]
pub(crate) fn bake_instances(
    source: &SourcePad<'_>,
    expansion: &Expansion<'_>,
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_ast: &BTreeMap<String, ExprNode>,
    profiles: &mut PadProfiles,
    out: &mut Vec<LibPad>,
    warnings: &mut Vec<crate::warning::BakeWarning>,
) -> Result<(), SketchError> {
    let mut ctx = EvalContext {
        params: params_ast.clone(),
        array_index: Some((0, 0)),
    };
    // Close up: each kept instance takes the number of its rank in the
    // numbering's order, so the suppressed ones leave no gap (#3257).
    let basis = &expansion.basis;
    let ranks = (basis.suppressed_pads == SuppressedPads::CloseUp).then(|| {
        let places: Vec<usize> = expansion
            .instances
            .iter()
            .filter(|x| x.own)
            .map(|x| place_of(basis, x.flat))
            .collect();
        closed_up_ranks(&places)
    });
    for (k, instance) in expansion.instances.iter().filter(|x| x.own).enumerate() {
        let attr = attr_for(sketch, instance, source.pad);
        let number = match sketch
            .override_for(instance.key.0, instance.key.1, instance.key.2)
            .and_then(|o| o.number.clone())
        {
            Some(number) => number,
            None => match &ranks {
                Some(ranks) => number_at_place(basis, ranks[k], &mut ctx, warnings, source.id),
                None => number_at(basis, instance.flat, &mut ctx, warnings, source.id),
            },
        };
        // An open or self-crossing profile bakes no instance (mockup row 219).
        let profile = profiles.of(&attr, sketch, solve);
        if refuses_profile(&attr, &number, profile, sketch, solve, warnings) {
            continue;
        }
        ctx.array_index = Some(instance.index);
        let (dx, dy) = instance.place.offset_from(source.at);
        let mut baked = bake_one_pad(
            source.id,
            &attr,
            profile,
            &ctx,
            dx,
            dy,
            Some(number),
            sketch,
            solve,
            warnings,
        )?;
        baked.rotation = instance.place.turn_deg(baked.rotation);
        out.push(baked);
    }
    Ok(())
}
