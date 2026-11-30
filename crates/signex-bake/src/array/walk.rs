//! The instances of one array for the Properties preview
//! ([`super::preview`]): where each sits relative to the source, which
//! number it gets and whether depopulation drops it. The preview has no
//! solve, so it walks the counts, steps and masks here, by the rules the
//! bake's walk (`super::layout`) lays them out with.

use std::collections::BTreeMap;

use signex_expr::{ExprNode, LiteralContext, parse};
use signex_sketch::SketchError;
use signex_sketch::array::{GridDepopulation, NumberingScheme};
use signex_sketch::expr::eval::{EvalContext, eval};
use signex_sketch::id::SketchEntityId;

use super::numbering::{derive_pad_number, derive_swept_pad_number};
use crate::eval_util::{parse_in, strip_eq_prefix};
use crate::warning::{ArrayLabel, BakeWarning, CountField, MaskSlot};

/// One instance of an array.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Instance {
    /// Index along the array (`i`) and, for a grid, the row (`j`).
    pub i: usize,
    pub j: usize,
    /// Offset from the source in mm. `None` only for a dropped instance
    /// whose spacing does not evaluate.
    pub offset_mm: Option<[f64; 2]>,
    /// The pad number the numbering scheme gives it.
    pub number: String,
    /// Dropped by the depopulation mask or the suppressed list.
    pub is_skipped: bool,
    /// Dropped by the depopulation mask, whether or not the suppressed list
    /// holds it too: such an instance stays dropped when the list changes.
    pub is_masked: bool,
}

/// How a walk ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Walked {
    /// Every instance was visited.
    Done,
    /// A count or sweep is not usable; the warning is pushed.
    Refused,
    /// More instances than the walk's limit (`None` on overflow); nothing
    /// was visited.
    TooMany(Option<usize>),
}

/// What every walk shares.
pub(super) struct Walk<'a> {
    pub source: SketchEntityId,
    pub numbering: &'a NumberingScheme,
    pub params_ast: &'a BTreeMap<String, ExprNode>,
    /// Most instances the walk visits. Dropped instances are visited too:
    /// the preview draws them.
    pub limit: usize,
}

/// The visitor gets each instance, the context bound to its index and the
/// walk's warnings (so the bake's warnings keep their order).
pub(super) type Visit<'v> =
    dyn FnMut(Instance, &EvalContext, &mut Vec<BakeWarning>) -> Result<(), SketchError> + 'v;

impl Walk<'_> {
    fn context(&self) -> EvalContext {
        EvalContext {
            params: self.params_ast.clone(),
            array_index: Some((0, 0)),
        }
    }

    /// `count` instances stepped by (`dx`, `dy`), with an optional
    /// depopulation whose list holds `(i, 0)` entries.
    #[allow(
        clippy::too_many_arguments,
        reason = "a linear array is three expressions, its depopulation and the visitor"
    )]
    pub fn linear(
        &self,
        count_expr: &str,
        dx_expr: &str,
        dy_expr: &str,
        depopulation: Option<&GridDepopulation>,
        warnings: &mut Vec<BakeWarning>,
        visit: &mut Visit<'_>,
    ) -> Result<Walked, SketchError> {
        let source = self.source;
        // Parse once; only `array_index` changes between instances.
        let count_ast = parse_in(count_expr, LiteralContext::Count)?;
        let dx_ast = parse_in(dx_expr, LiteralContext::Length)?;
        let dy_ast = parse_in(dy_expr, LiteralContext::Length)?;
        let mask_ast = mask_ast(depopulation)?;
        let mut ctx = self.context();
        let Some(count) = super::eval_count(
            ArrayLabel::Linear,
            CountField::Count,
            source,
            &count_ast,
            &ctx,
            warnings,
        )?
        else {
            return Ok(Walked::Refused);
        };
        if count <= 0 {
            warnings.push(BakeWarning::LinearCountRefused { source, count });
            return Ok(Walked::Refused);
        }
        let count = count as usize;
        if count > self.limit {
            return Ok(Walked::TooMany(Some(count)));
        }
        for i in 0..count {
            ctx.array_index = Some((i, 0));
            // The mask is read for a listed instance too, so it stays
            // dropped when the list leaves it out.
            let is_masked = !mask_keeps(mask_ast.as_ref(), &ctx, warnings, |error| {
                BakeWarning::DepopulationFailed {
                    label: ArrayLabel::Linear,
                    source,
                    slot: MaskSlot::Index(i),
                    error,
                }
            });
            let is_skipped = is_suppressed(depopulation, i, 0) || is_masked;
            let offset_mm = if is_skipped {
                let dx = crate::params::eval_length_mm(&dx_ast, &ctx).ok();
                let dy = crate::params::eval_length_mm(&dy_ast, &ctx).ok();
                dx.zip(dy).map(|(dx, dy)| [i as f64 * dx, i as f64 * dy])
            } else {
                let dx = crate::params::eval_length_mm(&dx_ast, &ctx)?;
                let dy = crate::params::eval_length_mm(&dy_ast, &ctx)?;
                Some([i as f64 * dx, i as f64 * dy])
            };
            let mut dropped_warnings = Vec::new();
            let number_warnings = if is_skipped {
                &mut dropped_warnings
            } else {
                &mut *warnings
            };
            let number = derive_pad_number(self.numbering, i, &mut ctx, number_warnings, source);
            ctx.array_index = Some((i, 0));
            let instance = Instance {
                i,
                j: 0,
                offset_mm,
                number,
                is_skipped,
                is_masked,
            };
            visit(instance, &ctx, warnings)?;
        }
        Ok(Walked::Done)
    }

    /// `nx` × `ny` cells stepped by (`dx`, `dy`), row by row.
    #[allow(
        clippy::too_many_arguments,
        reason = "a grid is four expressions, its depopulation and the visitor"
    )]
    pub fn grid(
        &self,
        nx_expr: &str,
        ny_expr: &str,
        dx_expr: &str,
        dy_expr: &str,
        depopulation: Option<&GridDepopulation>,
        warnings: &mut Vec<BakeWarning>,
        visit: &mut Visit<'_>,
    ) -> Result<Walked, SketchError> {
        let source = self.source;
        let nx_ast = parse_in(nx_expr, LiteralContext::Count)?;
        let ny_ast = parse_in(ny_expr, LiteralContext::Count)?;
        let dx_ast = parse_in(dx_expr, LiteralContext::Length)?;
        let dy_ast = parse_in(dy_expr, LiteralContext::Length)?;
        let mask_ast = mask_ast(depopulation)?;
        let mut ctx = self.context();
        let Some(nx) = super::eval_count(
            ArrayLabel::Grid,
            CountField::Nx,
            source,
            &nx_ast,
            &ctx,
            warnings,
        )?
        else {
            return Ok(Walked::Refused);
        };
        let Some(ny) = super::eval_count(
            ArrayLabel::Grid,
            CountField::Ny,
            source,
            &ny_ast,
            &ctx,
            warnings,
        )?
        else {
            return Ok(Walked::Refused);
        };
        if nx <= 0 || ny <= 0 {
            warnings.push(BakeWarning::GridSizeRefused { source, nx, ny });
            return Ok(Walked::Refused);
        }
        let (nx, ny) = (nx as usize, ny as usize);
        match nx.checked_mul(ny) {
            Some(total) if total <= self.limit => {}
            total => return Ok(Walked::TooMany(total)),
        }
        for j in 0..ny {
            for i in 0..nx {
                ctx.array_index = Some((i, j));
                let is_masked = !mask_keeps(mask_ast.as_ref(), &ctx, warnings, |error| {
                    BakeWarning::DepopulationFailed {
                        label: ArrayLabel::Grid,
                        source,
                        slot: MaskSlot::Cell(i, j),
                        error,
                    }
                });
                let is_skipped = is_suppressed(depopulation, i, j) || is_masked;
                let offset_mm = if is_skipped {
                    let dx = crate::params::eval_length_mm(&dx_ast, &ctx).ok();
                    let dy = crate::params::eval_length_mm(&dy_ast, &ctx).ok();
                    dx.zip(dy).map(|(dx, dy)| [i as f64 * dx, j as f64 * dy])
                } else {
                    let dx = crate::params::eval_length_mm(&dx_ast, &ctx)?;
                    let dy = crate::params::eval_length_mm(&dy_ast, &ctx)?;
                    Some([i as f64 * dx, j as f64 * dy])
                };
                // A dropped cell's number never reaches the bake, so its
                // numbering warnings are not the bake's.
                let mut dropped_warnings = Vec::new();
                let number_warnings = if is_skipped {
                    &mut dropped_warnings
                } else {
                    &mut *warnings
                };
                let number = derive_swept_pad_number(
                    self.numbering,
                    i,
                    j,
                    nx,
                    Some(ny),
                    &mut ctx,
                    number_warnings,
                    source,
                );
                ctx.array_index = Some((i, j));
                let instance = Instance {
                    i,
                    j,
                    offset_mm,
                    number,
                    is_skipped,
                    is_masked,
                };
                visit(instance, &ctx, warnings)?;
            }
        }
        Ok(Walked::Done)
    }

    /// `count` instances of the source turned about `center_mm`, sweeping
    /// the sweep angle; the source itself is instance 0.
    #[allow(
        clippy::too_many_arguments,
        reason = "a polar array is two points, two expressions, its depopulation and the visitor"
    )]
    pub fn polar(
        &self,
        source_mm: (f64, f64),
        center_mm: (f64, f64),
        count_expr: &str,
        sweep_angle_expr: &str,
        depopulation: Option<&GridDepopulation>,
        warnings: &mut Vec<BakeWarning>,
        visit: &mut Visit<'_>,
    ) -> Result<Walked, SketchError> {
        let source = self.source;
        let ((sx, sy), (cx, cy)) = (source_mm, center_mm);
        let count_ast = parse_in(count_expr, LiteralContext::Count)?;
        let sweep_ast = parse_in(sweep_angle_expr, LiteralContext::Angle)?;
        let mut ctx = self.context();
        let Some(count) = super::eval_count(
            ArrayLabel::Polar,
            CountField::Count,
            source,
            &count_ast,
            &ctx,
            warnings,
        )?
        else {
            return Ok(Walked::Refused);
        };
        if count <= 0 {
            warnings.push(BakeWarning::PolarCountRefused { source, count });
            return Ok(Walked::Refused);
        }
        let count = count as usize;
        if count > self.limit {
            return Ok(Walked::TooMany(Some(count)));
        }
        // The sweep is an angle in degrees or radians; the evaluator keeps
        // the written unit, so convert. Anything but an angle refuses.
        let sweep_q = eval(&sweep_ast, &ctx).map_err(SketchError::Expr)?;
        let Ok(sweep_rad) = sweep_q.as_rad() else {
            warnings.push(BakeWarning::PolarSweepNotAnAngle { source });
            return Ok(Walked::Refused);
        };
        let mask_ast = mask_ast(depopulation)?;
        let denom = (count as f64).max(1.0);
        let (dx_src, dy_src) = (sx - cx, sy - cy);
        for i in 0..count {
            // `j` is always 0 for a polar array.
            let is_masked = mask_ast.as_ref().is_some_and(|ast| {
                ctx.array_index = Some((i, 0));
                !mask_keeps(Some(ast), &ctx, warnings, |error| {
                    BakeWarning::DepopulationFailed {
                        label: ArrayLabel::Polar,
                        source,
                        slot: MaskSlot::Index(i),
                        error,
                    }
                })
            });
            let is_skipped = is_suppressed(depopulation, i, 0) || is_masked;
            let theta = (i as f64) * sweep_rad / denom;
            let (sin_t, cos_t) = theta.sin_cos();
            let rx = cx + dx_src * cos_t - dy_src * sin_t;
            let ry = cy + dx_src * sin_t + dy_src * cos_t;
            let mut dropped_warnings = Vec::new();
            let number_warnings = if is_skipped {
                &mut dropped_warnings
            } else {
                &mut *warnings
            };
            let number = derive_pad_number(self.numbering, i, &mut ctx, number_warnings, source);
            ctx.array_index = Some((i, 0));
            let instance = Instance {
                i,
                j: 0,
                // Offset = rotated source − source, so i = 0 is the source.
                offset_mm: Some([rx - sx, ry - sy]),
                number,
                is_skipped,
                is_masked,
            };
            visit(instance, &ctx, warnings)?;
        }
        Ok(Walked::Done)
    }
}

/// The depopulation mask, parsed once. An empty mask means "suppressed
/// list only" (the parser rejects empty input).
fn mask_ast(depopulation: Option<&GridDepopulation>) -> Result<Option<ExprNode>, SketchError> {
    depopulation
        .filter(|d| !d.mask_expr.trim().is_empty())
        .map(|d| parse(strip_eq_prefix(&d.mask_expr)))
        .transpose()
        .map_err(SketchError::Expr)
}

/// Whether cell `(i, j)` is in the suppressed list, which drops it
/// independently of the mask.
fn is_suppressed(depopulation: Option<&GridDepopulation>, i: usize, j: usize) -> bool {
    let (i, j) = (i as u32, j as u32);
    depopulation.is_some_and(|d| {
        d.suppressed_instances
            .iter()
            .any(|&(si, sj)| si == i && sj == j)
    })
}

/// The mask keeps a cell while it is non-zero. An evaluation failure keeps
/// the cell and is warned, never silently dropped.
fn mask_keeps(
    mask: Option<&ExprNode>,
    ctx: &EvalContext,
    warnings: &mut Vec<BakeWarning>,
    failed: impl FnOnce(signex_expr::ExprError) -> BakeWarning,
) -> bool {
    let Some(ast) = mask else {
        return true;
    };
    match eval(ast, ctx) {
        Ok(q) => q.value.abs() >= 1e-9,
        Err(e) => {
            warnings.push(failed(e));
            true
        }
    }
}
