//! Phase 5.4 + 7.3 — solve-on-edit dispatcher.
//!
//! Applies a [`SketchEdit`] to the footprint's `Option<SketchData>`,
//! then runs the LM solver, captures DOF colouring, and (Phase 7.3)
//! invokes `signex_bake` to regenerate `Footprint::pads` from the
//! solved sketch.
//!
//! Design:
//! - The dispatcher is a free function so it can be unit-tested
//!   without spinning up an iced runtime.
//! - The solver is always live. v0.22 stripped the previous
//!   auto-pause hysteresis: a "paused" state was confusing for both
//!   users and the downstream Signex AI agent reading solver state.
//!   A solve is bounded by one work budget; a large sketch can exhaust
//!   it, and that is reported, not hidden.
//! - All `SketchError` cases — including an exhausted work budget — propagate as
//!   `SketchError::SolveFailed`. The `_with_warnings` wrappers
//!   surface them in `state.solve_warnings`; nothing is silently
//!   swallowed.

use crate::library::editor::footprint::state::FootprintContent;
use signex_i18n::{RenderTranslatable, Translatable, ids};
use signex_library::primitive::footprint::Footprint;
use signex_sketch::id::SketchEntityId;
use signex_sketch::{SketchData, SketchError, SolveError, parameter};

use super::sketch_bake::{bake_solution, discard_failed_solve};
use super::sketch_conflict::{mutate_solve_or_revert, was_reverted};
use super::sketch_mode::SketchEdit;
use super::sketch_warning::{LoggedWarning, SketchWarning, SolveWarning};
use super::state::FootprintEditorState;
use crate::library::messages::RoleTag;

/// Apply a single [`SketchEdit`] and (if the sketch is non-trivial
/// and live-solve is not paused) run a solve + bake.
///
/// `state` is the editor's in-memory state; `footprint` is the
/// authoritative library primitive whose `sketch` and `pads` fields
/// the dispatcher mutates.
pub fn apply_sketch_edit(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
    edit: SketchEdit,
) -> Result<(), SketchError> {
    mutate_solve_or_revert(state, content, footprint, |fp| apply_edit_inner(fp, edit))
}

/// The warnings in `current` that were not in the previous solve's set,
/// remembering `current` as the new set. A drag re-solves every frame
/// with the same warnings; only a change in the set reaches the log.
pub(in crate::library::editor::footprint) fn take_unlogged_warnings(
    current: &[SketchWarning],
    logged: &mut Vec<LoggedWarning>,
) -> Vec<SketchWarning> {
    let keyed: Vec<(LoggedWarning, SketchWarning)> =
        current.iter().map(|w| (logged_key(w), w.clone())).collect();
    take_unlogged_keyed(&keyed, logged)
}

/// The key `warning` is logged under. A failed edit's text is the key its
/// failure was logged under, unless [`solve_failure_key`] names it.
fn logged_key(warning: &SketchWarning) -> LoggedWarning {
    match warning {
        SketchWarning::EditFailed(text) => LoggedWarning::Failure(text.clone()),
        other => LoggedWarning::Warning(other.clone()),
    }
}

/// The logged form of a skipped redundancy pass.
pub(in crate::library::editor::footprint) fn logged_redundancy_skip() -> LoggedWarning {
    LoggedWarning::Warning(SketchWarning::Solve(SolveWarning::RedundancySkipped))
}

/// [`take_unlogged_warnings`] for a bake: a skipped redundancy pass is
/// reported by the off-thread answer, not the solve, so the bake's reset
/// must not make an already-logged skip look new when the next answer
/// repeats it. `redundancy::apply` forgets it once a pass completes.
pub(in crate::library::editor::footprint) fn take_unlogged_bake_warnings(
    current: &[SketchWarning],
    logged: &mut Vec<LoggedWarning>,
) -> Vec<SketchWarning> {
    let skip = logged_redundancy_skip();
    let skip_was_logged = logged.contains(&skip);
    let fresh = take_unlogged_warnings(current, logged);
    if skip_was_logged && !logged.contains(&skip) {
        logged.push(skip);
    }
    fresh
}

/// [`take_unlogged_warnings`] over `(key, warning)` pairs: the set
/// comparison uses the key, the returned warnings are the warning.
pub(super) fn take_unlogged_keyed(
    current: &[(LoggedWarning, SketchWarning)],
    logged: &mut Vec<LoggedWarning>,
) -> Vec<SketchWarning> {
    let fresh = current
        .iter()
        .filter(|(key, _)| !logged.contains(key))
        .map(|(_, warning)| warning.clone())
        .collect();
    logged.clear();
    logged.extend(current.iter().map(|(key, _)| key.clone()));
    fresh
}

/// The key a solve failure is de-duplicated on: the error variant plus the
/// fields that stay put while a drag re-solves. `DidNotConverge` keeps its
/// iteration count but not the residual, and `BudgetExceeded` keeps the
/// budget but not the work spent, so a sketch that never converges is one
/// log entry rather than one per pointer tick.
pub(super) fn solve_failure_key(error: &SketchError) -> String {
    match error {
        SketchError::SolveFailed(SolveError::DidNotConverge { iters, .. }) => {
            format!("did-not-converge:{iters}")
        }
        SketchError::SolveFailed(SolveError::BudgetExceeded { budget, .. }) => {
            format!("budget-exceeded:{budget}")
        }
        other => format!("{other}"),
    }
}

/// The key of a rejected edit's named conflict, built from what the
/// conflicting constraints are (their kind and the entity they act on), not
/// their ids: the UI mints a fresh id for the constraint on every attempt, so
/// the same click again is the same conflict. A conflict between other
/// constraints has other rows and so another key.
fn rejected_conflict_key(state: &FootprintEditorState) -> Option<String> {
    let mut rows: Vec<String> = state
        .conflict
        .rows()
        .iter()
        .map(|r| format!("{}@{:?}", r.kind_label, r.focus))
        .collect();
    if rows.is_empty() {
        return None;
    }
    rows.sort();
    Some(format!("rejected:{}", rows.join(",")))
}

/// Record `error` in `state.solve_warnings` and return the warnings that
/// have not been logged since the set last changed. The bake warnings key on
/// themselves, the failure on [`solve_failure_key`].
pub(super) fn unlogged_failure_warnings(
    state: &mut FootprintEditorState,
    error: &SketchError,
) -> Vec<SketchWarning> {
    state
        .solve_warnings
        .push(SketchWarning::EditFailed(format!("{error}")));
    let last = state.solve_warnings.len() - 1;
    let failure_key = was_reverted(error)
        .then(|| rejected_conflict_key(state))
        .flatten()
        .unwrap_or_else(|| solve_failure_key(error));
    let keyed: Vec<(LoggedWarning, SketchWarning)> = state
        .solve_warnings
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let key = if i == last {
                LoggedWarning::Failure(failure_key.clone())
            } else {
                logged_key(w)
            };
            (key, w.clone())
        })
        .collect();
    take_unlogged_keyed(&keyed, &mut state.logged_solve_warnings)
}

/// Surface a failed edit: Properties-strip warning plus the Messages
/// panel. A named conflict was reverted and says so; any other failure
/// (no convergence, an empty conflict, a zero-length line) left the edit in
/// place and says that. A drag fails the same way on every pointer tick, so
/// the log gets the message once per change of the warning set, not once per
/// tick (the Properties strip shows it for as long as it holds).
pub(super) fn report_solve_failure(state: &mut FootprintEditorState, error: &SketchError) {
    let failed = SketchWarning::EditFailed(format!("{error}"));
    for warning in unlogged_failure_warnings(state, error) {
        let message = if warning != failed {
            warning.log_line()
        } else {
            let id = if was_reverted(error) {
                ids::SKETCH_WARNING_LOG_REJECTED
            } else {
                ids::SKETCH_WARNING_LOG_KEPT
            };
            Translatable::new(id)
                .arg("error", error.to_string())
                .render_en_us()
        };
        crate::diagnostics::log_warning(message);
    }
}

/// Same as [`apply_sketch_edit`] but captures any returned
/// [`SketchError`] into `state.solve_warnings` instead of dropping it.
/// Used at app-dispatch call sites where there is no caller to
/// propagate the error to — the inspector strip surfaces the warning
/// list to the user.
pub fn apply_sketch_edit_with_warnings(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
    edit: SketchEdit,
) {
    if let Err(e) = apply_sketch_edit(state, content, footprint, edit) {
        report_solve_failure(state, &e);
    }
}

/// v0.16.2 — apply a [`RoleTag`] change to the entity at `id`.
///
/// Behaviour:
/// 1. Snapshot the next pad-designator from the existing pad attrs
///    (excluding the target entity) so re-assigning Pad after a clear
///    doesn't double-issue a number.
/// 2. Clear every `*Attr` slot on the target entity.
/// 3. Set the matching attr per `role` with sensible defaults. Pad
///    role on a non-Point entity is a silent no-op (the construction
///    geometry doesn't carry a position the bake can use).
/// 4. Run a solve + bake so the new geometry materialises in
///    `Footprint::pads / silk_f / silk_b / courtyard / mask_openings
///    / mask_excludes / paste_apertures / pours / keepouts / cutouts`.
///
/// Returns `Err(SketchError)` only if the solver fails. The
/// no-op-on-non-Point case returns `Ok(())` so the caller can shrug
/// it off without inspecting the geometry.
pub fn apply_sketch_role(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
    id: SketchEntityId,
    role: RoleTag,
) -> Result<(), SketchError> {
    mutate_solve_or_revert(state, content, footprint, |fp| {
        set_entity_role(fp, id, role)
    })
}

/// `_with_warnings` companion to [`apply_sketch_role`] — captures the
/// solver error into `state.solve_warnings` instead of propagating.
pub fn apply_sketch_role_with_warnings(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
    id: SketchEntityId,
    role: RoleTag,
) {
    if let Err(e) = apply_sketch_role(state, content, footprint, id, role) {
        report_solve_failure(state, &e);
    }
}

/// Mutates the entity's role attrs in place. Pure — no solver work.
/// Visible to tests so they can assert the shape of the resulting
/// Entity without spinning up a solve.
pub fn set_entity_role(footprint: &mut Footprint, id: SketchEntityId, role: RoleTag) {
    use signex_sketch::attr::{
        BoardCutoutAttr, CourtyardAttr, KeepoutAttr, KeepoutKinds, MaskExcludeAttr,
        MaskOpeningAttr, PadAttr, PadKind, PadShape, PadSide, PasteApertureAttr,
        PasteAperturePattern, PourAttr, SilkAttr, ThermalRelief,
    };
    use signex_sketch::entity::EntityKind;
    use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};

    let sketch = match footprint.sketch.as_mut() {
        Some(s) => s,
        None => return,
    };

    // Snapshot the next pad designator before we mutate; counts every
    // pad attr OTHER than the target entity's, so re-assigning Pad to
    // an already-Pad entity yields the same number we just cleared.
    let next_pad_num = sketch
        .entities
        .iter()
        .filter(|e| e.id != id)
        .filter_map(|e| e.pad.as_ref())
        .filter_map(|attr| attr.number.parse::<u32>().ok())
        .max()
        .unwrap_or(0)
        + 1;

    let entity = match sketch.entities.iter_mut().find(|e| e.id == id) {
        Some(e) => e,
        None => return,
    };

    // A board role on the wrong shape (a V-score off a line, a hole off
    // a circle) leaves the entity as it was (#2518).
    if !role.fits(&entity.kind) {
        return;
    }
    // A pad needs a point: a profile becomes one through `profile_roles`,
    // and this entity keeps the role it has.
    if role == RoleTag::Pad && !matches!(entity.kind, EntityKind::Point { .. }) {
        return;
    }

    // Clear every role attr first — fresh slate before assigning.
    entity.pad = None;
    entity.silk = None;
    entity.courtyard = None;
    entity.mask_opening = None;
    entity.mask_exclude = None;
    entity.paste_aperture = None;
    entity.pour = None;
    entity.keepout = None;
    entity.board_cutout = None;
    entity.v_score = None;
    entity.board_outline = false;
    entity.mounting_hole = None;
    entity.board_slot = None;
    entity.mechanical = None;
    entity.component_anchor = None;

    let is_point = matches!(entity.kind, EntityKind::Point { .. });

    match role {
        RoleTag::Unassigned => {
            // Already cleared above.
        }
        RoleTag::Pad => {
            if is_point {
                entity.pad = Some(PadAttr {
                    number: next_pad_num.to_string(),
                    kind: PadKind::Smd,
                    side: PadSide::Top,
                    shape: PadShape::Rect,
                    size_x_expr: "1mm".into(),
                    size_y_expr: "1mm".into(),
                    rotation_expr: None,
                    offset_x_expr: None,
                    offset_y_expr: None,
                    drill: None,
                    mask_margin_expr: None,
                    paste_margin_expr: None,
                    paste_apertures: PasteAperturePattern::Single,
                    ..PadAttr::default()
                });
            }
            // Non-Point: silent no-op (Pad attr requires a single point
            // anchor; lines and arcs would have ambiguous bake geometry).
        }
        RoleTag::SilkTop => {
            entity.silk = Some(SilkAttr {
                layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
            });
        }
        RoleTag::SilkBottom => {
            entity.silk = Some(SilkAttr {
                layer: PcbLayer::Technical(TechnicalLayer::SilkscreenBottom),
            });
        }
        RoleTag::Courtyard => {
            entity.courtyard = Some(CourtyardAttr {});
        }
        RoleTag::Keepout => {
            entity.keepout = Some(KeepoutAttr {
                layer: PcbLayer::Copper(CopperLayer::Top),
                kinds: KeepoutKinds::NO_ROUTING,
            });
        }
        RoleTag::Cutout => {
            entity.board_cutout = Some(BoardCutoutAttr {
                edge_radius_expr: None,
                through: true,
                ..BoardCutoutAttr::default()
            });
        }
        RoleTag::MaskOpeningTop => {
            entity.mask_opening = Some(MaskOpeningAttr {
                layer: PcbLayer::Technical(TechnicalLayer::SolderMaskTop),
            });
        }
        RoleTag::MaskOpeningBottom => {
            entity.mask_opening = Some(MaskOpeningAttr {
                layer: PcbLayer::Technical(TechnicalLayer::SolderMaskBottom),
            });
        }
        RoleTag::MaskExcludeTop => {
            entity.mask_exclude = Some(MaskExcludeAttr {
                layer: PcbLayer::Technical(TechnicalLayer::SolderMaskTop),
            });
        }
        RoleTag::MaskExcludeBottom => {
            entity.mask_exclude = Some(MaskExcludeAttr {
                layer: PcbLayer::Technical(TechnicalLayer::SolderMaskBottom),
            });
        }
        RoleTag::PourTop => {
            entity.pour = Some(PourAttr {
                layer: PcbLayer::Copper(CopperLayer::Top),
                net: None,
                fill_type: Default::default(),
                thermal_relief: ThermalRelief::default(),
                clearance_expr: None,
                min_thickness_expr: None,
                priority: 0,
                corners: Default::default(),
                corner_size: 0.0,
            });
        }
        RoleTag::PourBottom => {
            entity.pour = Some(PourAttr {
                layer: PcbLayer::Copper(CopperLayer::Bottom),
                net: None,
                fill_type: Default::default(),
                thermal_relief: ThermalRelief::default(),
                clearance_expr: None,
                min_thickness_expr: None,
                priority: 0,
                corners: Default::default(),
                corner_size: 0.0,
            });
        }
        RoleTag::PasteApertureTop => {
            entity.paste_aperture = Some(PasteApertureAttr {
                layer: PcbLayer::Technical(TechnicalLayer::PasteTop),
            });
        }
        RoleTag::PasteApertureBottom => {
            entity.paste_aperture = Some(PasteApertureAttr {
                layer: PcbLayer::Technical(TechnicalLayer::PasteBottom),
            });
        }
        // The board roles (#2518); `fits` above checked the shape.
        RoleTag::BoardOutline => entity.board_outline = true,
        RoleTag::MountingHole => {
            entity.mounting_hole = Some(signex_sketch::attr::MountingHoleAttr::default());
        }
        RoleTag::VScore => {
            entity.v_score = Some(signex_sketch::attr::VScoreHintAttr::default());
        }
        // Decision 2 (2026-11-20): a slot is a cutout the bake checks; a
        // pour starts on top copper, a drawing on Mechanical 1 and an anchor
        // with no component, each picked in Properties.
        RoleTag::Slot => {
            entity.board_cutout = Some(BoardCutoutAttr {
                edge_radius_expr: None,
                through: true,
                ..BoardCutoutAttr::default()
            });
            entity.board_slot = Some(Default::default());
        }
        RoleTag::BoardPour => {
            entity.pour = Some(PourAttr {
                layer: PcbLayer::Copper(CopperLayer::Top),
                net: None,
                fill_type: Default::default(),
                thermal_relief: ThermalRelief::default(),
                clearance_expr: None,
                min_thickness_expr: None,
                priority: 0,
                corners: Default::default(),
                corner_size: 0.0,
            });
        }
        RoleTag::MechanicalLayer => entity.mechanical = Some(Default::default()),
        RoleTag::ComponentAnchor => entity.component_anchor = Some(Default::default()),
    }
}

/// Read the current [`RoleTag`] of an entity by inspecting which
/// `*Attr` slot is populated. Returns `RoleTag::Unassigned` when no
/// role attr is set (the default for fresh entities). Used by the
/// inspector to highlight the active dropdown value.
pub fn current_role_of(entity: &signex_sketch::entity::Entity) -> RoleTag {
    use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};

    if entity.pad.is_some() {
        return RoleTag::Pad;
    }
    if let Some(silk) = entity.silk.as_ref() {
        return match silk.layer {
            PcbLayer::Technical(TechnicalLayer::SilkscreenTop) => RoleTag::SilkTop,
            PcbLayer::Technical(TechnicalLayer::SilkscreenBottom) => RoleTag::SilkBottom,
            _ => RoleTag::SilkTop,
        };
    }
    if entity.courtyard.is_some() {
        return RoleTag::Courtyard;
    }
    if entity.keepout.is_some() {
        return RoleTag::Keepout;
    }
    // A slot is a cutout too; it reads as the role that set it.
    if entity.board_slot.is_some() {
        return RoleTag::Slot;
    }
    if entity.mechanical.is_some() {
        return RoleTag::MechanicalLayer;
    }
    if entity.component_anchor.is_some() {
        return RoleTag::ComponentAnchor;
    }
    if entity.board_cutout.is_some() {
        return RoleTag::Cutout;
    }
    if let Some(m) = entity.mask_opening.as_ref() {
        return match m.layer {
            PcbLayer::Technical(TechnicalLayer::SolderMaskTop) => RoleTag::MaskOpeningTop,
            PcbLayer::Technical(TechnicalLayer::SolderMaskBottom) => RoleTag::MaskOpeningBottom,
            _ => RoleTag::MaskOpeningTop,
        };
    }
    if let Some(m) = entity.mask_exclude.as_ref() {
        return match m.layer {
            PcbLayer::Technical(TechnicalLayer::SolderMaskTop) => RoleTag::MaskExcludeTop,
            PcbLayer::Technical(TechnicalLayer::SolderMaskBottom) => RoleTag::MaskExcludeBottom,
            _ => RoleTag::MaskExcludeTop,
        };
    }
    if let Some(p) = entity.pour.as_ref() {
        return match p.layer {
            PcbLayer::Copper(CopperLayer::Top) => RoleTag::PourTop,
            PcbLayer::Copper(CopperLayer::Bottom) => RoleTag::PourBottom,
            _ => RoleTag::PourTop,
        };
    }
    if let Some(p) = entity.paste_aperture.as_ref() {
        return match p.layer {
            PcbLayer::Technical(TechnicalLayer::PasteTop) => RoleTag::PasteApertureTop,
            PcbLayer::Technical(TechnicalLayer::PasteBottom) => RoleTag::PasteApertureBottom,
            _ => RoleTag::PasteApertureTop,
        };
    }
    if entity.board_outline {
        return RoleTag::BoardOutline;
    }
    if entity.mounting_hole.is_some() {
        return RoleTag::MountingHole;
    }
    if entity.v_score.is_some() {
        return RoleTag::VScore;
    }
    RoleTag::Unassigned
}

/// Mutates `footprint.sketch` per the edit. Idempotent on its inputs
/// so the test harness can inspect intermediate state.
pub(super) fn apply_edit_inner(footprint: &mut Footprint, edit: SketchEdit) {
    let sketch = footprint.sketch.get_or_insert_with(SketchData::default);
    match edit {
        SketchEdit::AddEntity(e) => sketch.entities.push(*e),
        SketchEdit::DeleteEntity(id) => {
            // Structural cascade: lines/arcs/circles built on the entity
            // and every constraint or array naming a removed entity go with it, in
            // this one mutation (one undo step).
            let removed = sketch.remove_entity_cascade(id);
            let others = removed.entities.len().saturating_sub(1);
            if others > 0 || !removed.constraints.is_empty() || !removed.arrays.is_empty() {
                crate::diagnostics::log_info(format!(
                    "Deleting a sketch entity also removed {others} dependent entity(ies), {} constraint(s) and {} array(s)",
                    removed.constraints.len(),
                    removed.arrays.len()
                ));
            }
            if removed.repaired > 0 {
                crate::diagnostics::log_warning(format!(
                    "Repaired {} dangling sketch reference(s) left by an earlier edit",
                    removed.repaired
                ));
            }
        }
        SketchEdit::MovePoint { id, dx, dy } => {
            for ent in sketch.entities.iter_mut() {
                if ent.id == id
                    && let signex_sketch::entity::EntityKind::Point { x, y } = &mut ent.kind
                {
                    *x += dx;
                    *y += dy;
                }
            }
        }
        SketchEdit::AddConstraint(c) => sketch.constraints.push(c),
        SketchEdit::DeleteConstraint(id) => sketch.constraints.retain(|c| c.id != id),
        SketchEdit::EditParameter { name, expr } => sketch.parameters.insert(name, expr),
        SketchEdit::DeleteParameter { name } => {
            sketch.parameters.0.remove(&name);
        }
        SketchEdit::SetMode(_) | SketchEdit::ForceRebuild => {
            // Mode lives in FootprintEditorState and is set by the
            // iced update path before calling this function; nothing
            // to apply at the SketchData level.
        }
    }
}

/// Resolve parameters, run LM, capture DOF, bake pads.
///
/// v0.22 — solver is always live, no hysteresis, no pause state. All
/// `SolveError` variants (including `BudgetExceeded`) propagate as
/// `SketchError::SolveFailed` so the `_with_warnings` wrappers
/// surface them to the user in `state.solve_warnings`. Minted pads add
/// free points to the sketch (a rectangular pad 5, a rounded-rectangle pad
/// 17, none fixed); points no constraint touches stay out of the solve
/// (#1055), so pads cost solve work only once they are constrained.
pub(super) fn solve_and_bake(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
) -> Result<(), SketchError> {
    // An inline solve covers every edit made so far, so a drag solve still
    // running off-thread is stale the moment this one starts.
    // Every path that reaches here settles an owed drag solve first; a
    // batch still pending would be dropped without a rollback or collapse.
    debug_assert!(
        !content.sketch_solve.has_unsolved(),
        "an inline solve discarded an unsettled drag batch"
    );
    if content.sketch_solve.has_unsolved() {
        crate::diagnostics::log_warning(
            "Sketch solve: an unsettled drag batch was discarded by an inline solve",
        );
    }
    content.sketch_solve.supersede();

    let sketch = match footprint.sketch.as_ref() {
        Some(s) => s,
        None => return Ok(()),
    };

    state.solve_warnings.clear();

    let resolved = parameter::resolve(&sketch.parameters).map_err(SketchError::Expr)?;

    // Runs synchronously inside `update`, for edits that are not a drag tick (a
    // drag tick solves off the UI thread, #1047, under the same budget). The LM work of the whole solve (first run,
    // retry, offset undo, conflict narrowing) draws on ONE work budget,
    // `Solver::work_budget`, so a solve that fails is bounded: measured in
    // release, roughly 90 to 150 ms at the default budget. A solve that converges
    // also runs the DOF analysis, which the budget does not bound: 14 ms at
    // n = 254, and for an already-converged sketch 92 ms at n = 574
    // (under-constrained) or 400 to 520 ms at n = 510 (fully constrained).
    // The redundancy pass is left out and runs off-thread (#1685). A
    // converged sketch is never refused for its size, so it still bakes.
    match content
        .sketch_solver
        .solve_deferring_redundancy(sketch, &resolved)
    {
        Ok(out) => bake_solution(state, content, footprint, &resolved, out)?,
        Err(e) => return Err(discard_failed_solve(state, content, e)),
    }
    Ok(())
}
