//! Which pattern instance a baked pad is (mockup row 192, item D1): the key a per-instance
//! override of that pad is stored under, and the other way, where the pad
//! of a key bakes.

use std::collections::HashSet;

use signex_sketch::array::ArrayId;
use signex_sketch::attr::PadKind;
use signex_sketch::expr::eval::EvalContext;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;
use signex_sketch::solver::state::point_xy;

use super::links::Walk;
use super::overrides::attr_for;
use crate::eval_util::opt_eval_length;
use crate::pad_profile::standard_pad;

/// How close (mm) a pad must sit to an instance's place to be it: well
/// under any pitch, well over the float noise of two placements.
pub(super) const SAME_PLACE_MM: f64 = 1e-6;

/// The key of one pattern instance, as [`SketchData::override_for`] reads it.
type InstanceKey = (ArrayId, u32, u32);

/// The pattern instance a pad baked at `position` is, as `(pattern, i, j)`
/// keyed like [`SketchData::override_for`]: `(array, i, j)` of a plain
/// array, `(array, outer slot, inner instance)` of one that repeats another
/// pattern, `(mirror, mirrored instance, 0)` of a mirror. A plain array's
/// `(0, 0)` is its source pad. `None` when no pattern places a pad there.
/// Positions come from `solve`, as the bake reads them.
pub fn instance_at(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    position: (f64, f64),
) -> Option<InstanceKey> {
    find_instance(
        sketch,
        solve,
        |_| true,
        |key, (x, y)| {
            ((x - position.0).abs() < SAME_PLACE_MM && (y - position.1).abs() < SAME_PLACE_MM)
                .then_some(key)
        },
    )
}

/// Where the pad of instance `key` bakes, mm: the inverse of
/// [`instance_at`], for every kind of key it names (a plain array's, a
/// linked pattern's, a mirror's), the instance's own override offset
/// included. `None` when the pattern does not expand or places no pad
/// under that key; a linked pattern's outer slot 0 is its source's
/// instances, which the source places under its own keys.
pub fn instance_position(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    key: InstanceKey,
) -> Option<(f64, f64)> {
    find_instance(
        sketch,
        solve,
        |id| id == key.0,
        |at_key, at| (at_key == key).then_some(at),
    )
}

/// Where the pads of instances `keys` bake, mm, as [`instance_position`]
/// places each, walking each pattern `keys` names once (so a redraw with
/// many overrides walks a pattern once, not once per override). A key
/// whose pattern does not expand or places no pad under it has no place;
/// the places come in the bake's order.
pub fn instance_positions(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    keys: &[InstanceKey],
) -> Vec<(f64, f64)> {
    let wanted: HashSet<InstanceKey> = keys.iter().copied().collect();
    let patterns: HashSet<ArrayId> = keys.iter().map(|k| k.0).collect();
    let mut places = Vec::new();
    find_instance(
        sketch,
        solve,
        |id| patterns.contains(&id),
        |key, at| {
            if wanted.contains(&key) {
                places.push(at);
            }
            None::<()>
        },
    );
    places
}

/// Walk the instances each pattern `only` takes bakes itself, in the bake's
/// order, with the place its pad bakes at, and return the first `pick`
/// takes. The place is the pad's own: a profile pad that bakes as a
/// standard shape (a rectangle or a slot) bakes at its profile's centre
/// shifted by the instance's offset, as `pad::bake_one_pad` places it;
/// any other pad at the instance's point plus its offset.
fn find_instance<T>(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    only: impl Fn(ArrayId) -> bool,
    mut pick: impl FnMut(InstanceKey, (f64, f64)) -> Option<T>,
) -> Option<T> {
    let resolved = signex_sketch::parameter::resolve(&sketch.parameters).ok()?;
    let params_ast = crate::params::params_ast(&crate::params::table_units(sketch), &resolved);
    let mut ignored = Vec::new();
    let patterns = sketch
        .arrays
        .iter()
        .map(|a| a.id)
        .chain(sketch.pattern_mirrors.iter().map(|m| m.id))
        .filter(|id| only(*id));
    for id in patterns {
        let Some(source) = sketch.innermost_source(id) else {
            continue;
        };
        let Some(pad) = sketch
            .entities
            .iter()
            .find(|e| e.id == source)
            .and_then(|e| e.pad.as_ref())
        else {
            continue;
        };
        let Some(at) = point_xy(source, &solve.result.state, &solve.result.index, sketch) else {
            continue;
        };
        let walk = Walk::new(sketch, solve, &params_ast, &mut ignored).expand(id);
        let Ok(Some(expansion)) = walk else {
            continue;
        };
        let mut ctx = EvalContext {
            params: params_ast.clone(),
            array_index: None,
        };
        for instance in expansion.instances.iter().filter(|x| x.own) {
            ctx.array_index = Some(instance.index);
            let attr = attr_for(sketch, instance, pad);
            let standard = (attr.kind != PadKind::Fiducial)
                .then(|| standard_pad(&attr, sketch, solve))
                .flatten();
            let placed = match standard {
                Some(s) => {
                    let (dx, dy) = instance.place.offset_from(at);
                    (s.centre[0] + dx, s.centre[1] + dy)
                }
                None => {
                    let ox = opt_eval_length(&attr.offset_x_expr, &ctx).ok().flatten();
                    let oy = opt_eval_length(&attr.offset_y_expr, &ctx).ok().flatten();
                    let (x, y) = instance.place.apply(at);
                    (x + ox.unwrap_or(0.0), y + oy.unwrap_or(0.0))
                }
            };
            if let Some(found) = pick(instance.key, placed) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "instance_at_tests.rs"]
mod tests;
