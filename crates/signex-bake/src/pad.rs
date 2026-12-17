//! Pad bake — turns SketchData + solved state into Vec<Pad>.
//!
//! Phase 7 Task 7.1 of the v0.13 sketch-mode plan. Walks every entity
//! tagged with [`PadAttr`], evaluates its expression strings against
//! the resolved parameter table, and emits one
//! [`signex_library::primitive::footprint::Pad`] per entity.
//!
//! Layer-name strings are produced by
//! [`crate::layer_label::layer_label`] so the baked
//! footprint matches the label set ("Top Layer", "Top Solder", "Top
//! Paste", …) used by the rest of the Signex PCB taxonomy.
//!
//! Cleanroom: no third-party constraint-solver, footprint-generator,
//! or numerical-library source consulted.
//!
//! # Scope
//!
//! v0.14 baseline (with v0.14 lib variant additions):
//! - `PadKind::{Smd, Tht, NptHole, ConnectorPad, Castellated, Fiducial}`
//!   all bake to native `LibPadKind` variants. v0.13 used to fall
//!   back Castellated→Tht and Fiducial→Smd with warnings; v0.14 ships
//!   the variants directly so those warnings are gone.
//! - `PadShape::Chamfered { chamfer_ratio_expr, corners }` bakes to
//!   `LibPadShape::Chamfered` natively (was RoundRect approximation
//!   in v0.13).
//! - `PadShape::Custom(SketchProfile)` traces the closed profile (Lines
//!   and Arcs) into a custom pad polygon.
//! - `PasteAperturePattern::{Grid, Custom}` warn + fall back to
//!   `Single` (one aperture).
//! - Closed-profile attrs other than `pad` (silk / courtyard /
//!   mask_opening / mask_exclude / paste_aperture / pour / keepout /
//!   board_cutout / v_score) are baked by their respective
//!   `crate::silk` / `crate::courtyard` / `crate::mask` / `crate::pour`
//!   modules. `bake_pads` no longer warns about them — the dispatcher
//!   invokes those modules separately.
//! - `construction = true` entities are skipped silently.

use std::collections::{BTreeMap, HashMap, HashSet};

use signex_expr::ExprNode;
use signex_expr::{LiteralContext, UnitFamily, parse};
use signex_library::primitive::footprint::{
    ChamferedCorners as LibChamferedCorners, Drill as LibDrill, LayerId, Pad as LibPad,
    PadKind as LibPadKind, PadShape as LibPadShape, Polygon as LibPolygon,
};
use signex_sketch::SketchError;
use signex_sketch::attr::{
    ChamferedCorners as SkChamferedCorners, CustomPadShape, PadAttr, PadKind, PadShape, PadSide,
    PasteAperturePattern,
};
use signex_sketch::expr::eval::{EvalContext, eval};
use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;
use signex_sketch::solver::state::point_xy;
use signex_types::pcb::Point;
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_pad_shape::trapezoid_corners;

use crate::array::ArrayPass;
use crate::eval_util::{eval_length, opt_eval_length, parse_in, strip_eq_prefix};
use crate::layer_label::layer_id;
use crate::pad_profile::{BakesAs, PadProfile, PadProfiles, refuses_profile};
use crate::warning::BakeWarning;

/// Bake every entity tagged with [`PadAttr`] into a [`LibPad`]. Adds a
/// warning to `warnings` for what a pad ignores or falls back on. The
/// sources the arrays claim are left to [`crate::bake_arrays`]; a caller
/// that wants both bakes [`bake_pads_and_arrays`], which bakes each array
/// once.
pub fn bake_pads(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_canonical: &HashMap<String, f64>,
    out: &mut Vec<LibPad>,
    warnings: &mut Vec<BakeWarning>,
) -> Result<(), SketchError> {
    lone_pads_after_arrays(sketch, solve, params_canonical, out, warnings).map(drop)
}

/// [`bake_pads`] and then [`crate::bake_arrays`], with each array baked
/// once: the pass that tells which sources the arrays claim is the one
/// whose pads and warnings are appended (#3763).
pub fn bake_pads_and_arrays(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_canonical: &HashMap<String, f64>,
    out: &mut Vec<LibPad>,
    warnings: &mut Vec<BakeWarning>,
) -> Result<(), SketchError> {
    lone_pads_after_arrays(sketch, solve, params_canonical, out, warnings)?.emit(out, warnings)
}

/// Bake every array, held back, then the lone pads into `out`; the arrays
/// are handed back for the caller to append or drop.
fn lone_pads_after_arrays(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_canonical: &HashMap<String, f64>,
    out: &mut Vec<LibPad>,
    warnings: &mut Vec<BakeWarning>,
) -> Result<ArrayPass, SketchError> {
    let params_ast = crate::params::params_ast(&solve.param_units, params_canonical);
    let mut profiles = PadProfiles::default();
    let arrays = ArrayPass::run(sketch, solve, &params_ast, &mut profiles);
    let claimed = arrays.claimed_sources();
    bake_lone_pads(
        sketch,
        solve,
        &params_ast,
        &claimed,
        &mut profiles,
        out,
        warnings,
    )?;
    Ok(arrays)
}

/// Bake every pad but the array sources in `claimed`.
fn bake_lone_pads(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_ast: &BTreeMap<String, ExprNode>,
    claimed: &HashSet<SketchEntityId>,
    profiles: &mut PadProfiles,
    out: &mut Vec<LibPad>,
    warnings: &mut Vec<BakeWarning>,
) -> Result<(), SketchError> {
    // Every lone pad shares one EvalContext, with no array_index.
    let ctx = EvalContext {
        params: params_ast.clone(),
        array_index: None,
    };

    // An array source is baked by its array as instance 0, numbered by the
    // array's scheme (and possibly depopulated). Baking it here as well would
    // stack a second pad, with the source's own number, on top of instance 0.
    // Skipping the source here, rather than instance 0 there, keeps the
    // array's numbering and depopulation indices intact. An array that is
    // skipped with a warning (zero count, over the cap, ...) produces no
    // instance 0, so its source is baked here like any other pad.
    for entity in &sketch.entities {
        if entity.bake_skipped() || claimed.contains(&entity.id) {
            continue;
        }
        let pad_attr = match entity.pad.as_ref() {
            Some(p) => p,
            None => continue,
        };

        // An open or self-crossing profile bakes no pad (mockup row 219).
        let profile = profiles.of(pad_attr, sketch, solve);
        if refuses_profile(pad_attr, &pad_attr.number, profile, sketch, solve, warnings) {
            continue;
        }
        let pad = bake_one_pad(
            entity.id, pad_attr, profile, &ctx, 0.0, 0.0, None, sketch, solve, warnings,
        )?;
        out.push(pad);
    }

    // v0.14.1: every closed-profile attr now has its own bake module
    // (silk / courtyard / mask / paste / pour / keepout / cutout /
    // v_score). The dispatcher invokes all of them alongside
    // `bake_pads`; no per-attr warning is needed in this loop anymore.

    Ok(())
}

/// Per-pad bake — exposed `pub(crate)` so `array::bake_arrays` can
/// reuse the body without code duplication.
///
/// `extra_dx` / `extra_dy` are the array offset (mm) added on top of
/// the pad's own `offset_x_expr` / `offset_y_expr`.
/// `extra_pad_number`, when `Some`, overrides `pad_attr.number`
/// (LinearArray numbering scheme).
/// `profile` is the one [`PadProfiles::of`] gave for `pad_attr`.
#[expect(
    clippy::too_many_arguments,
    reason = "10 arguments: the full pad geometry is passed positionally rather than boxed into a struct the callers do not otherwise need"
)]
pub(crate) fn bake_one_pad(
    sketch_point_id: SketchEntityId,
    pad_attr: &PadAttr,
    profile: Option<&PadProfile>,
    ctx: &EvalContext,
    extra_dx: f64,
    extra_dy: f64,
    extra_pad_number: Option<String>,
    sketch: &SketchData,
    solve: &FullSolveOutput,
    warnings: &mut Vec<BakeWarning>,
) -> Result<LibPad, SketchError> {
    // Look up the sketch point.
    let (px, py) = point_xy(
        sketch_point_id,
        &solve.result.state,
        &solve.result.index,
        sketch,
    )
    .ok_or(SketchError::EntityNotFound(sketch_point_id))?;

    // Position = sketch point + array offset + per-pad authored offset.
    let ox = opt_eval_length(&pad_attr.offset_x_expr, ctx)?.unwrap_or(0.0);
    let oy = opt_eval_length(&pad_attr.offset_y_expr, ctx)?.unwrap_or(0.0);
    // A profile pad's outline is drawn in the sketch, so the pattern's shift
    // moves the pad and not the outline's reference: every instance gets the
    // source's outline (mockup row 219).
    let source_position = [px + ox, py + oy];
    let standard = if pad_attr.kind == PadKind::Fiducial {
        None
    } else {
        profile.and_then(|profile| profile.standard)
    };
    let position = match &standard {
        Some(s) => [s.centre[0] + extra_dx, s.centre[1] + extra_dy],
        None => [source_position[0] + extra_dx, source_position[1] + extra_dy],
    };

    let (size_x, size_y) = match &standard {
        Some(s) => (s.size[0], s.size[1]),
        None => (
            eval_length(&pad_attr.size_x_expr, ctx)?,
            eval_length(&pad_attr.size_y_expr, ctx)?,
        ),
    };

    let rotation = rotation_deg(&pad_attr.rotation_expr, ctx)?;

    let pad_number = extra_pad_number.unwrap_or_else(|| pad_attr.number.clone());
    let is_fiducial = pad_attr.kind == PadKind::Fiducial;

    let mask_margin = match opt_eval_length(&pad_attr.mask_margin_expr, ctx)? {
        Some(v) => Some(v),
        None if is_fiducial => Some(1.0),
        None => None,
    };

    // Fiducials never get paste; ignore any authored paste expression.
    let paste_margin = if is_fiducial {
        if pad_attr.paste_margin_expr.is_some() {
            warnings.push(BakeWarning::FiducialPasteIgnored {
                pad: pad_number.clone(),
            });
        }
        None
    } else {
        opt_eval_length(&pad_attr.paste_margin_expr, ctx)?
    };

    let drill = match &pad_attr.drill {
        Some(d) => Some(LibDrill {
            diameter: eval_length(&d.diameter_expr, ctx)?,
            slot_length: opt_eval_length(&d.slot_length_expr, ctx)?,
        }),
        None => None,
    };
    if is_fiducial && drill.is_some() {
        warnings.push(BakeWarning::FiducialDrillIgnored {
            pad: pad_number.clone(),
        });
    }

    let shape = if is_fiducial {
        if !matches!(pad_attr.shape, PadShape::Round) {
            warnings.push(BakeWarning::FiducialShapeForced {
                pad: pad_number.clone(),
            });
        }
        LibPadShape::Round
    } else if let Some(s) = &standard {
        match s.shape {
            BakesAs::Oval => LibPadShape::Oval,
            BakesAs::Rect | BakesAs::Custom => LibPadShape::Rect,
        }
    } else {
        bake_shape(
            &pad_attr.shape,
            ctx,
            warnings,
            &pad_number,
            profile,
            source_position,
        )?
    };
    warn_trapezoid_without_copper(&shape, [size_x, size_y], &pad_number, warnings);

    // Warn on paste-aperture patterns we don't bake yet.
    match &pad_attr.paste_apertures {
        PasteAperturePattern::Single => {}
        PasteAperturePattern::Grid { .. } => warnings.push(BakeWarning::PasteGridIgnored {
            pad: pad_number.clone(),
        }),
        PasteAperturePattern::Custom { .. } => warnings.push(BakeWarning::PasteCustomIgnored {
            pad: pad_number.clone(),
        }),
    }

    let layers = if is_fiducial {
        fiducial_layers(pad_attr.side)
    } else {
        derive_layers(pad_attr.kind, pad_attr.side)
    };

    let mask_top = opt_eval_length(&pad_attr.stack.mask_top_expr, ctx)?;
    let mask_bottom = opt_eval_length(&pad_attr.stack.mask_bottom_expr, ctx)?;
    let paste_top = opt_eval_length(&pad_attr.stack.paste_top_expr, ctx)?;
    let paste_bottom = opt_eval_length(&pad_attr.stack.paste_bottom_expr, ctx)?;

    Ok(LibPad {
        number: pad_number,
        kind: lib_kind(pad_attr.kind),
        shape,
        size: [size_x, size_y],
        position,
        rotation,
        layers,
        drill: if is_fiducial { None } else { drill },
        solder_mask_margin: mask_margin,
        paste_margin,
        template: pad_attr.template.clone(),
        template_library: pad_attr.library.clone(),
        paste_margin_top: paste_top,
        paste_margin_bottom: paste_bottom,
        paste_enabled_top: pad_attr.stack.paste_top_enabled,
        paste_enabled_bottom: pad_attr.stack.paste_bottom_enabled,
        mask_margin_top: mask_top,
        mask_margin_bottom: mask_bottom,
        mask_tented_top: pad_attr.stack.mask_top_tented,
        mask_tented_bottom: pad_attr.stack.mask_bottom_tented,
        thermal_relief: pad_attr.stack.thermal_relief,
        corner_radius_pct: pad_attr.stack.corner_radius_pct,
        feature_top: pad_attr.feature_top,
        feature_bottom: pad_attr.feature_bottom,
        testpoint: pad_attr.testpoint,
        electrical_type: pad_attr.electrical_type,
        net: pad_attr.net.clone(),
        locked: pad_attr.locked,
        hole_tolerance_plus_mm: pad_attr.hole_tolerance_plus_mm,
        hole_tolerance_minus_mm: pad_attr.hole_tolerance_minus_mm,
        hole_rotation_deg: pad_attr.hole_rotation_deg,
        copper_offset_x_mm: pad_attr.copper_offset_x_mm,
        copper_offset_y_mm: pad_attr.copper_offset_y_mm,
        thermal: pad_attr.stack.thermal,
    })
}

/// Warn when a baked trapezoid's delta makes no copper with the pad's size
/// (the board's rule, `signex_types::pcb_pad_shape`): such a footprint is
/// refused when placed on a board.
fn warn_trapezoid_without_copper(
    shape: &LibPadShape,
    size: [f64; 2],
    pad_number: &str,
    warnings: &mut Vec<BakeWarning>,
) {
    let LibPadShape::Trapezoid { delta } = shape else {
        return;
    };
    let size = Point::new(size[0], size[1]);
    if let Err(fault) = trapezoid_corners(size, Point::new(delta[0], delta[1])) {
        warnings.push(BakeWarning::TrapezoidNoCopper {
            pad: pad_number.to_owned(),
            fault,
        });
    }
}

// ─────────────────────────────────────────────────────────────────────
// Helpers — expression eval
// ─────────────────────────────────────────────────────────────────────

fn rotation_deg(expr: &Option<String>, ctx: &EvalContext) -> Result<f64, SketchError> {
    match expr.as_deref() {
        Some(e) => {
            let ast = parse_in(e, LiteralContext::Angle)?;
            let q = eval(&ast, ctx).map_err(SketchError::Expr)?;
            match q.unit.family() {
                UnitFamily::Angle => {
                    // Convert canonical-rad to degrees.
                    Ok(q.as_rad().map_err(SketchError::Unit)?.to_degrees())
                }
                _ => Ok(q.value), // dimensionless treated as degrees
            }
        }
        None => Ok(0.0),
    }
}

// ─────────────────────────────────────────────────────────────────────
// Helpers — kind / shape / layer mapping
// ─────────────────────────────────────────────────────────────────────

fn lib_kind(k: PadKind) -> LibPadKind {
    match k {
        PadKind::Smd => LibPadKind::Smd,
        PadKind::Tht => LibPadKind::Tht,
        PadKind::NptHole => LibPadKind::NptHole,
        PadKind::ConnectorPad => LibPadKind::ConnectorPad,
        // v0.14: native Castellated + Fiducial variants.
        PadKind::Castellated => LibPadKind::Castellated,
        PadKind::Fiducial => LibPadKind::Fiducial,
    }
}

/// Translate sketch ChamferedCorners into the lib mirror enum.
fn map_corners(c: &SkChamferedCorners) -> LibChamferedCorners {
    LibChamferedCorners {
        top_left: c.top_left,
        top_right: c.top_right,
        bottom_left: c.bottom_left,
        bottom_right: c.bottom_right,
    }
}

/// Layer set for a Fiducial pad — copper + mask only, no paste.
fn fiducial_layers(side: PadSide) -> Vec<LayerId> {
    match side {
        PadSide::Top => vec![
            layer_id(PcbLayer::Copper(CopperLayer::Top)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskTop)),
        ],
        PadSide::Bottom => vec![
            layer_id(PcbLayer::Copper(CopperLayer::Bottom)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskBottom)),
        ],
        PadSide::All => vec![
            layer_id(PcbLayer::Copper(CopperLayer::Top)),
            layer_id(PcbLayer::Copper(CopperLayer::Bottom)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskTop)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskBottom)),
        ],
    }
}

/// Layer set for a normal pad based on mounting style + copper side.
///
/// Names produced by [`crate::layer_label::layer_label`].
fn derive_layers(kind: PadKind, side: PadSide) -> Vec<LayerId> {
    match (kind, side) {
        (PadKind::Smd | PadKind::ConnectorPad, PadSide::Top) => vec![
            layer_id(PcbLayer::Copper(CopperLayer::Top)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskTop)),
            layer_id(PcbLayer::Technical(TechnicalLayer::PasteTop)),
        ],
        (PadKind::Smd | PadKind::ConnectorPad, PadSide::Bottom) => vec![
            layer_id(PcbLayer::Copper(CopperLayer::Bottom)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskBottom)),
            layer_id(PcbLayer::Technical(TechnicalLayer::PasteBottom)),
        ],
        (PadKind::Smd | PadKind::ConnectorPad, PadSide::All) => vec![
            layer_id(PcbLayer::Copper(CopperLayer::Top)),
            layer_id(PcbLayer::Copper(CopperLayer::Bottom)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskTop)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskBottom)),
            layer_id(PcbLayer::Technical(TechnicalLayer::PasteTop)),
            layer_id(PcbLayer::Technical(TechnicalLayer::PasteBottom)),
        ],
        (PadKind::Tht | PadKind::Castellated, _) => vec![
            layer_id(PcbLayer::Copper(CopperLayer::Top)),
            layer_id(PcbLayer::Copper(CopperLayer::Bottom)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskTop)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskBottom)),
        ],
        (PadKind::NptHole, _) => vec![
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskTop)),
            layer_id(PcbLayer::Technical(TechnicalLayer::SolderMaskBottom)),
        ],
        // Fiducial is handled by `fiducial_layers` before this fn is
        // called; defending against future callers that might forget
        // that branch.
        (PadKind::Fiducial, side) => fiducial_layers(side),
    }
}

/// Map sketch `PadShape` to the library's baked `LibPadShape`.
fn bake_shape(
    s: &PadShape,
    ctx: &EvalContext,
    warnings: &mut Vec<BakeWarning>,
    pad_number: &str,
    profile: Option<&PadProfile>,
    pad_position: [f64; 2],
) -> Result<LibPadShape, SketchError> {
    Ok(match s {
        PadShape::Round => LibPadShape::Round,
        PadShape::Rect => LibPadShape::Rect,
        PadShape::Oval => LibPadShape::Oval,
        PadShape::RoundRect { radius_ratio_expr } => {
            let ast = parse(strip_eq_prefix(radius_ratio_expr)).map_err(SketchError::Expr)?;
            let q = eval(&ast, ctx).map_err(SketchError::Expr)?;
            // MD-8: ratio is dimensionless by spec. Treating `q.value`
            // raw silently honours `Quantity { value: 500, unit: Um }`
            // as 500 (then clamps to 0.5), discarding the user's unit
            // intent. `as_count()?` rejects expressions with physical
            // units up front.
            let ratio = q.as_count()?.clamp(0.0, 0.5);
            LibPadShape::RoundRect {
                radius_ratio: ratio,
            }
        }
        PadShape::Chamfered {
            chamfer_ratio_expr,
            corners,
        } => {
            // v0.14: native Chamfered bake — chamfer_ratio in [0, 0.5].
            // As with RoundRect above, the ratio is dimensionless by
            // spec; `as_count()?` rejects expressions carrying physical
            // units up front instead of silently baking their raw
            // scalar (`"20um"` → 20 → clamped to 0.5).
            let ast = parse(strip_eq_prefix(chamfer_ratio_expr)).map_err(SketchError::Expr)?;
            let q = eval(&ast, ctx).map_err(SketchError::Expr)?;
            LibPadShape::Chamfered {
                chamfer_ratio: q.as_count()?.clamp(0.0, 0.5),
                corners: map_corners(corners),
            }
        }
        PadShape::Trapezoid {
            delta_x_expr,
            delta_y_expr,
        } => LibPadShape::Trapezoid {
            delta: [
                eval_length(delta_x_expr, ctx)?,
                eval_length(delta_y_expr, ctx)?,
            ],
        },
        PadShape::Custom(CustomPadShape::StaticPoints { points }) => {
            LibPadShape::Custom(LibPolygon {
                points: points.clone(),
            })
        }
        PadShape::Custom(CustomPadShape::SketchProfile { .. }) => {
            // v0.14.1: the closed profile traced from source[0] (`profile`,
            // `None` when the source list is empty), its vertices
            // translated into pad-local mm (less the pad's footprint
            // position), as LibPadShape::Custom. On any trace failure,
            // fall back to bbox Rect with a warning so the bake doesn't
            // poison the whole pad.
            let Some(profile) = profile else {
                warnings.push(BakeWarning::CustomProfileEmpty {
                    pad: pad_number.to_owned(),
                });
                return Ok(LibPadShape::Rect);
            };
            match &profile.traced {
                Ok(world_pts) => {
                    let local_pts: Vec<[f64; 2]> = world_pts
                        .iter()
                        .map(|&[x, y]| [x - pad_position[0], y - pad_position[1]])
                        .collect();
                    LibPadShape::Custom(LibPolygon { points: local_pts })
                }
                Err(error) => {
                    warnings.push(BakeWarning::CustomProfileTraceFailed {
                        pad: pad_number.to_owned(),
                        error: error.clone(),
                    });
                    LibPadShape::Rect
                }
            }
        }
    })
}
