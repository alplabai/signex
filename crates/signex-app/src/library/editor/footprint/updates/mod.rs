//! Update logic for the standalone Footprint editor.
//!
//! `apply_footprint_primitive_edit` is the router: the pre-match `msg`
//! rewrite, the exhaustive dispatch match, and the shared pad/undo helpers.
//! Each concern's arms live in a sibling module and are reached through one
//! `|`-grouped delegating arm per concern (ADR-0001 D1/D2). The former
//! monolithic `sketch` module is itself now split by sketch concern
//! into the `sketch/` folder (ui / placement / entities / pad_bridge /
//! constraints / tools):
//!
//!   sketch::{ui, placement, entities, pad_bridge, constraints, tools}
//!   · active_bar · geometry · selection · context_menu · view

mod active_bar;
mod attempt;
#[cfg(test)]
mod attempt_tests;
mod context_menu;
mod custom_shape;
mod draw_layer;
#[cfg(test)]
mod draw_layer_tests;
mod geometry;
mod layer_graphics;
#[cfg(test)]
mod layer_graphics_tests;
#[cfg(test)]
mod no_edit_tests;
#[cfg(test)]
mod pad_bridge_tests;
mod pad_moves;
#[cfg(test)]
mod pad_moves_tests;
mod pad_reset;
mod pad_scope;
mod renumber;
mod selection;
mod sketch;
#[cfg(test)]
mod stored_profile_pad_tests;
mod view;

pub(crate) use active_bar::{apply_filter_preset, capture_filter_preset};
pub(crate) use custom_shape::hold_custom_shape_change;
pub(crate) use pad_moves::pads_needed;
pub(crate) use pad_reset::reset_overrides;
pub(crate) use sketch::pattern_kind::drop_stale_centre_pick;
pub(crate) use sketch::pattern_kind::kind_picked as pattern_kind_picked;
pub(crate) use sketch::solved::{settle_pending_inline, take_back_owed};

use crate::library::editor::footprint::sketch_solve_task;
use crate::library::messages::FootprintEditorMsg;

/// v0.14 — apply an [`AlignOp`] to the pads at `indices` in `state`,
/// in place. `step` is the spacing increment (mm) for the
/// Increase/Decrease ops — pass the active grid step. Centre-based
/// throughout: a pad's "position" is its centre, so aligning edges and
/// aligning centres coincide once sizes are equal; for mixed sizes we
/// follow Altium's pad-centre convention (the Properties X/Y is the
/// centre). Callers guarantee `indices` is deduped, in range, and long
/// enough (≥2 for align, ≥3 for distribute).
///
/// [`AlignOp`]: crate::library::editor::footprint::state::AlignOp
fn align_pads(
    content: &mut crate::library::editor::footprint::state::FootprintContent,
    indices: &[usize],
    op: crate::library::editor::footprint::state::AlignOp,
    step: f64,
) {
    // Snapshot centres in selection order, run the pure geometry, then
    // write the results back to the same pads. Indexing is safe — the
    // caller guarantees every index is in range.
    let centres: Vec<(f64, f64)> = indices
        .iter()
        .map(|&i| content.pads[i].position_mm)
        .collect();
    let out = apply_align(&centres, op, step);
    for (&i, &new_centre) in indices.iter().zip(out.iter()) {
        content.pads[i].position_mm = new_centre;
    }
}

/// Pure geometry for [`align_pads`]: take pad CENTRES (in selection
/// order), apply `op`, and return the new centres in the SAME order.
/// `step` is the spacing increment (mm) used only by the
/// Increase/Decrease ops. Factored out as a free function so the
/// geometry is unit-testable without a `FootprintEditorState`.
///
/// Conventions (Altium pad-centre parity):
/// - Left/Right/Top/Bottom move every centre to the extreme centre on
///   that axis (min/max). The cross axis is untouched, which is why the
///   plain and "maintain spacing" variants share an op.
/// - CenterH/CenterV move centres to the selection mean on that axis.
/// - DistributeH/V keep the two extreme pads fixed and re-space the
///   middles at equal centre-to-centre gaps, preserving left→right /
///   top→bottom order.
/// - Increase/Decrease grow/shrink every gap by `step` (span changes by
///   `step*(n-1)`), pivoting about the mean so the centroid is fixed.
fn apply_align(
    centres: &[(f64, f64)],
    op: crate::library::editor::footprint::state::AlignOp,
    step: f64,
) -> Vec<(f64, f64)> {
    use crate::library::editor::footprint::state::AlignOp;

    let mut out = centres.to_vec();
    let n = centres.len();
    if n == 0 {
        return out;
    }

    let min_x = centres.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
    let max_x = centres
        .iter()
        .map(|c| c.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = centres.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
    let max_y = centres
        .iter()
        .map(|c| c.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let mean_x = centres.iter().map(|c| c.0).sum::<f64>() / n as f64;
    let mean_y = centres.iter().map(|c| c.1).sum::<f64>() / n as f64;

    match op {
        AlignOp::Left => out.iter_mut().for_each(|c| c.0 = min_x),
        AlignOp::Right => out.iter_mut().for_each(|c| c.0 = max_x),
        AlignOp::Top => out.iter_mut().for_each(|c| c.1 = min_y),
        AlignOp::Bottom => out.iter_mut().for_each(|c| c.1 = max_y),
        AlignOp::CenterH => out.iter_mut().for_each(|c| c.0 = mean_x),
        AlignOp::CenterV => out.iter_mut().for_each(|c| c.1 = mean_y),
        AlignOp::DistributeH => {
            // Rank the selection by X, then place each at an equal gap
            // between the fixed extremes.
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| {
                centres[a]
                    .0
                    .partial_cmp(&centres[b].0)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let gap = (max_x - min_x) / (n as f64 - 1.0);
            for (rank, &idx) in order.iter().enumerate() {
                out[idx].0 = min_x + gap * rank as f64;
            }
        }
        AlignOp::DistributeV => {
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| {
                centres[a]
                    .1
                    .partial_cmp(&centres[b].1)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            let gap = (max_y - min_y) / (n as f64 - 1.0);
            for (rank, &idx) in order.iter().enumerate() {
                out[idx].1 = min_y + gap * rank as f64;
            }
        }
        AlignOp::IncreaseHSpacing => scale_axis(&mut out, SpacingAxis::X, mean_x, step, true),
        AlignOp::DecreaseHSpacing => scale_axis(&mut out, SpacingAxis::X, mean_x, step, false),
        AlignOp::IncreaseVSpacing => scale_axis(&mut out, SpacingAxis::Y, mean_y, step, true),
        AlignOp::DecreaseVSpacing => scale_axis(&mut out, SpacingAxis::Y, mean_y, step, false),
    }
    out
}

/// Axis selector for [`scale_axis`].
#[derive(Clone, Copy)]
enum SpacingAxis {
    X,
    Y,
}

/// Expand (`expand=true`) or contract the centre-to-centre gaps of
/// `centres` along `axis`, pivoting about `pivot`. Every gap changes by
/// `step`, so the outermost span changes by `step*(n-1)`; relative
/// spacing is preserved by scaling each offset from the pivot by
/// `new_span / old_span`. Contract is clamped so the span never goes
/// negative. No-op when all centres are coincident on that axis.
fn scale_axis(centres: &mut [(f64, f64)], axis: SpacingAxis, pivot: f64, step: f64, expand: bool) {
    let get = |c: &(f64, f64)| match axis {
        SpacingAxis::X => c.0,
        SpacingAxis::Y => c.1,
    };
    let lo = centres.iter().map(get).fold(f64::INFINITY, f64::min);
    let hi = centres.iter().map(get).fold(f64::NEG_INFINITY, f64::max);
    let old_span = hi - lo;
    if old_span <= f64::EPSILON {
        return;
    }
    let n = centres.len();
    let delta = step * (n as f64 - 1.0);
    let new_span = if expand {
        old_span + delta
    } else {
        (old_span - delta).max(0.0)
    };
    let factor = new_span / old_span;
    for c in centres.iter_mut() {
        let scaled = pivot + (get(c) - pivot) * factor;
        match axis {
            SpacingAxis::X => c.0 = scaled,
            SpacingAxis::Y => c.1 = scaled,
        }
    }
}

/// v0.26-E — apply Cut / Copy / Paste against the document-level
/// `pad_clipboard`. Split-borrowed at the call site so both the
/// editor and the clipboard slot are mutable.
///
/// Behaviour:
///  - **Copy**: clones the selected pad into the clipboard. No-op
///    when nothing is selected.
///  - **Cut**: Copy + delete; mirrors into the sketch + invalidates
///    the canvas cache.
///  - **Paste**: places a clone of the clipboard pad at the cursor
///    (or `original.position + (1mm, 1mm)` if cursor is unknown),
///    picks a free designator (max + 1), pre-computes a fresh
///    `sketch_entity_id` so the new pad mirrors into the sketch on
///    its first edit, and selects the new pad post-paste.
pub(crate) fn apply_footprint_clipboard_op(
    editor: &mut crate::app::FootprintDocument,
    clipboard: &mut Option<crate::library::editor::footprint::state::EditorPad>,
    msg: &FootprintEditorMsg,
) {
    use crate::library::editor::footprint::pad_to_sketch;
    use crate::library::editor::footprint::state::FootprintContent;

    match msg {
        FootprintEditorMsg::CopyPad => {
            let Some(idx) = editor.gui.state.selected_pad else {
                return;
            };
            let Some(pad) = editor.draft.content.pads.get(idx) else {
                return;
            };
            *clipboard = Some(pad.clone());
        }
        FootprintEditorMsg::CutPad => {
            let Some(idx) = editor.gui.state.selected_pad else {
                return;
            };
            // Snapshot history BEFORE the mutation so undo restores
            // the pad. Mirrors the v0.24 push_history pattern.
            editor.push_history();
            let did_delete = editor.with_parts(|state, content, primitive| {
                let Some(pad) = content.pads.get(idx).cloned() else {
                    return false;
                };
                *clipboard = Some(pad.clone());
                pad_to_sketch::mirror_delete_pad_from_sketch(&pad, primitive);
                state.delete_pad(content, idx);
                FootprintContent::sync_pads_to_primitive(content, primitive);
                true
            });
            if did_delete {
                editor.gui.canvas_cache.clear();
                editor.mark_dirty();
            }
        }
        FootprintEditorMsg::PastePad => {
            let Some(template) = clipboard.clone() else {
                return;
            };
            // Paste position: prefer the cursor; fall back to the
            // template''s original + a tiny diagonal offset so the
            // user sees the new pad rather than overlap.
            let (px, py) = match editor.gui.state.cursor_mm {
                Some((cx, cy)) => (cx, cy),
                None => (template.position_mm.0 + 1.0, template.position_mm.1 + 1.0),
            };
            // Pick a designator: max-existing + 1, falling back to
            // the template''s number when nothing parses.
            let next_num = editor
                .draft
                .content
                .pads
                .iter()
                .filter_map(|p| p.number.parse::<u64>().ok())
                .max()
                .map(|n| (n + 1).to_string())
                .unwrap_or_else(|| template.number.clone());
            editor.push_history();
            editor.with_parts(|state, content, primitive| {
                let mut new_pad = template.clone();
                new_pad.position_mm = (px, py);
                new_pad.number = next_num.clone();
                // Reset sketch links so the pad mirrors freshly into
                // the sketch (avoids two pads sharing an entity id).
                // `shape_params` is the third ownership field and was
                // cloned wholesale above: leaving it aliased the
                // TEMPLATE's parameter names and Arc ids, so editing
                // the pasted pad's corner radius / width / height in
                // the Properties panel silently resized the ORIGINAL.
                new_pad.sketch_entity_id = None;
                new_pad.corner_entity_ids = None;
                new_pad.shape_params.clear();
                // Mint the paste its own geometry NOW when the sketch
                // is already authored — `auto_mint_for_literal_pads`
                // early-returns on exactly that condition, so waiting
                // for it would leave the pasted pad unlinked forever.
                // When the sketch is NOT authored, auto-mint still
                // covers this pad along with its siblings, and minting
                // here would be what breaks it.
                if pad_to_sketch::sketch_is_authored(primitive) {
                    pad_to_sketch::mirror_add_pad_to_sketch(&mut new_pad, primitive);
                }
                content.pads.push(new_pad);
                let new_idx = content.pads.len() - 1;
                state.selected_pad = Some(new_idx);
                content.recompute_courtyard();
                FootprintContent::sync_pads_to_primitive(content, primitive);
            });
            editor.gui.canvas_cache.clear();
            editor.mark_dirty();
        }
        _ => {}
    }
}

/// Apply a primitive-editor event to a standalone Footprint editor
/// state. Mirrors the footprint-tab arms of `apply_inline_edit` but
/// against the path-keyed standalone state.
pub(crate) fn apply_footprint_primitive_edit(
    editor: &mut crate::app::FootprintDocument,
    msg: FootprintEditorMsg,
) {
    // The Mirror card's messages and picks are answered beside the editor
    // (`mirror_card::route`, mockup row 191). One that reaches the editor
    // writes nothing: a pick must not mint the click Point.
    {
        use crate::library::editor::footprint::sketch_mode::mirror_card;
        if mirror_card::is_card_pick(editor, &msg)
            || matches!(msg, FootprintEditorMsg::SketchMirrorCard(_))
        {
            return;
        }
    }
    // Role on a line or arc speaks for its closed profile (mockup row 190).
    let msg = sketch::profile_roles::route_role_pick(editor, msg);

    // A selection row of the right-click menu closes the menu, then runs
    // its action as that action's own edit (its own undo step).
    if let FootprintEditorMsg::ContextMenuAction(
        crate::library::editor::footprint::state::FootprintContextAction::OnSelection(pick),
    ) = msg
    {
        editor.gui.state.context_menu = None;
        return apply_footprint_primitive_edit(editor, context_menu::selection_message(pick));
    }

    // v0.24 Phase 1 (Track B) — capture an undo snapshot ahead of
    // any mutating message. Selection-only / cursor-tracking /
    // tool-state messages are pure UI state and don't need history;
    // everything else gets a snapshot so Ctrl+Z reverses it. The
    // dispatcher is the canonical entry point for footprint
    // mutations, so wrapping here covers every message type
    // uniformly without each arm needing its own push.
    //
    // The snapshot is taken now but only recorded once the edit is known to
    // be kept: a conflicting sketch edit is rejected and reverted, and must
    // leave no undo step, redo clear or dirty flag behind.
    let attempt = attempt::EditAttempt::begin(editor, &msg);
    let generation_before = editor.draft.content.sketch_solve.generation();
    let dirty_before = attempt.dirty_before();
    let point_before = attempt.point_before();
    route_primitive_edit(editor, msg);
    // A drag tick that left a solve owed also leaves an undo step, the
    // dirty flag and a cleared redo stack; park what a rejection must give
    // back before the settle below clears it.
    let tick_pending = editor
        .draft
        .content
        .sketch_solve
        .tick_pending(generation_before);
    let redo = if tick_pending {
        std::mem::take(editor.draft.history.redo_steps_mut())
    } else {
        Vec::new()
    };
    let (kept, evicted) = attempt.settle(editor);
    if editor.draft.content.sketch_solve.has_unsolved() {
        let history_len = editor.draft.history.undo_len();
        let step =
            (tick_pending && kept && editor.draft.content.sketch_solve.awaiting_first_step())
                .then(|| editor.draft.history.undo_steps().last().cloned())
                .flatten();
        editor
            .draft
            .content
            .sketch_solve
            .note_settled(sketch_solve_task::SettledTick {
                dirty_before,
                point_before,
                deferred: tick_pending,
                kept,
                history_len,
                evicted,
                step,
                redo,
            });
    }
    crate::library::editor::footprint::sketch_mode::exit::settle_outcome(editor);
    // An edit that deleted the pattern of an armed centre pick, or took it
    // out of Polar, drops the pick so the next press reaches the tool
    // (#3246).
    sketch::pattern_kind::drop_stale_centre_pick(editor);
}

/// Route one footprint-editor message to the slice that owns it.
fn route_primitive_edit(editor: &mut crate::app::FootprintDocument, msg: FootprintEditorMsg) {
    match msg {
        // Esc answers an open "Discard changes?" with Keep editing, as on a
        // board (`board_sketch_escape`, #2518).
        FootprintEditorMsg::ToolEscape | FootprintEditorMsg::SketchToolEscape
            if editor.gui.state.sketch_exit.confirming_discard =>
        {
            use crate::library::editor::footprint::sketch_mode::exit;
            exit::apply(editor, &FootprintEditorMsg::SketchDiscardCancelled);
        }
        // Esc answers an open "This pad / All pads" with Cancel (mockup row 192, item D1).
        FootprintEditorMsg::ToolEscape if editor.gui.state.pad_scope.is_some() => {
            use crate::library::editor::footprint::state::pad_scope::PadScope;
            pad_scope::apply(editor, PadScope::Cancel);
        }
        FootprintEditorMsg::PadScopeAnswered(scope) => pad_scope::apply(editor, scope),
        // Esc answers an open "Replace outline / Keep outline" with Keep.
        FootprintEditorMsg::ToolEscape if editor.gui.state.custom_shape_change.is_some() => {
            custom_shape::apply(editor, false)
        }
        FootprintEditorMsg::CustomShapeChangeAnswered(replace) => {
            custom_shape::apply(editor, replace)
        }
        FootprintEditorMsg::SketchProfilePadNameEdited { seed, name } => {
            sketch::profile_roles::set_pad_name(editor, seed, name)
        }
        FootprintEditorMsg::SelectLayerGraphics(..) | FootprintEditorMsg::SelectBoxed { .. } => {
            layer_graphics::apply(editor, msg)
        }
        FootprintEditorMsg::DrawLayerPicked(..) => draw_layer::apply(editor, msg),
        FootprintEditorMsg::SelectActiveIdx(..)
        | FootprintEditorMsg::ToggleSelectionFilter(..)
        | FootprintEditorMsg::SelectSilkF(..)
        | FootprintEditorMsg::DeleteSilkF
        | FootprintEditorMsg::MovePad { .. }
        | FootprintEditorMsg::CursorAt { .. }
        | FootprintEditorMsg::ViewScaleChanged { .. }
        | FootprintEditorMsg::SelectPad(..)
        | FootprintEditorMsg::SelectPads(..)
        | FootprintEditorMsg::DeleteSelected
        | FootprintEditorMsg::SetSelectionMode2d(..)
        | FootprintEditorMsg::SelectAllOnLayer
        | FootprintEditorMsg::LassoArm
        | FootprintEditorMsg::LassoAddVertex { .. }
        | FootprintEditorMsg::LassoCancel
        | FootprintEditorMsg::LassoCommit
        | FootprintEditorMsg::TouchingLineArm
        | FootprintEditorMsg::TouchingLineFirst { .. }
        | FootprintEditorMsg::TouchingLineCancel
        | FootprintEditorMsg::TouchingLineCommit { .. }
        | FootprintEditorMsg::SelectOverlapped
        | FootprintEditorMsg::SelectNextOverlapped
        | FootprintEditorMsg::SelectOffGridPads => selection::apply(editor, msg),

        FootprintEditorMsg::AddNewSibling
        | FootprintEditorMsg::AddPad { .. }
        | FootprintEditorMsg::AddVia { .. }
        | FootprintEditorMsg::TrackClick { .. }
        | FootprintEditorMsg::TrackCancel
        | FootprintEditorMsg::ArcClick { .. }
        | FootprintEditorMsg::ArcCancel
        | FootprintEditorMsg::PolygonClick { .. }
        | FootprintEditorMsg::PolygonCommit
        | FootprintEditorMsg::PolygonCancel
        | FootprintEditorMsg::AddText { .. }
        | FootprintEditorMsg::AddTextFrame { .. }
        | FootprintEditorMsg::AddHole { .. }
        | FootprintEditorMsg::MintBody3d
        | FootprintEditorMsg::MintExtrudedBody3d => geometry::apply(editor, msg),
        FootprintEditorMsg::SketchSelectMany(..)
        | FootprintEditorMsg::SketchSelect { .. }
        | FootprintEditorMsg::SketchSetTool(..)
        | FootprintEditorMsg::SketchLinetypePicked(..)
        | FootprintEditorMsg::SketchToolEscape
        | FootprintEditorMsg::SketchDimensionInput(..) => sketch::ui::apply(editor, msg),
        FootprintEditorMsg::SketchBakePreviewToggled
        | FootprintEditorMsg::SketchBakeRequested
        | FootprintEditorMsg::SketchDiscardRequested
        | FootprintEditorMsg::SketchDiscardConfirmed
        | FootprintEditorMsg::SketchDiscardCancelled => {
            use crate::library::editor::footprint::sketch_mode::{ExitOutcome, exit};
            use crate::library::editor::footprint::state::EditorMode;
            if exit::apply(editor, &msg) == ExitOutcome::Leave {
                view::apply(editor, FootprintEditorMsg::SetMode(EditorMode::Normal));
                if matches!(msg, FootprintEditorMsg::SketchBakeRequested) {
                    exit::record_outcome(editor);
                }
            }
        }
        FootprintEditorMsg::SketchPlacementInputChar(..)
        | FootprintEditorMsg::SketchPlacementInputBackspace
        | FootprintEditorMsg::SketchPlacementInputEnter
        | FootprintEditorMsg::SketchPlacementInputEscape
        | FootprintEditorMsg::SketchPlacementInputTab => sketch::placement::apply(editor, msg),
        FootprintEditorMsg::SketchPlacePoint { .. }
        | FootprintEditorMsg::SketchMovePoint { .. }
        | FootprintEditorMsg::SketchMoveLine { .. }
        | FootprintEditorMsg::SketchResizeRoundPad { .. } => sketch::entities::apply(editor, msg),
        FootprintEditorMsg::SketchSolved { .. } => sketch::solved::apply(editor, msg),
        FootprintEditorMsg::RedundancyChecked { .. } => sketch::redundancy::apply(editor, msg),
        FootprintEditorMsg::SketchSetRole { .. }
        | FootprintEditorMsg::SketchMakePadFromProfile
        | FootprintEditorMsg::SketchUnlinkCornerRadius { .. } => {
            sketch::pad_bridge::apply(editor, msg)
        }
        FootprintEditorMsg::SketchEditParameter { .. }
        | FootprintEditorMsg::SketchAddConstraintForSelection(..) => {
            sketch::constraints::apply(editor, msg)
        }
        FootprintEditorMsg::SketchToolClick { .. }
        | FootprintEditorMsg::SketchToolClickInferred { .. }
        | FootprintEditorMsg::SketchPlacePointInferred { .. }
        | FootprintEditorMsg::SketchMirrorApplied(_) => sketch::tools::apply(editor, msg),
        // Answered before the router (`mirror_card::route`).
        FootprintEditorMsg::SketchMirrorCard(_) => {}
        FootprintEditorMsg::ToggleLayer(..)
        | FootprintEditorMsg::LayersShowAllClicked
        | FootprintEditorMsg::LayersTopSideOnlyClicked
        | FootprintEditorMsg::ToggleAutoFit
        | FootprintEditorMsg::SetMode(..)
        | FootprintEditorMsg::TogglePlacementPause
        | FootprintEditorMsg::FitConsumed { .. }
        | FootprintEditorMsg::ZoomPillStepped { .. }
        | FootprintEditorMsg::ZoomPillFitClicked
        | FootprintEditorMsg::CopyPad
        | FootprintEditorMsg::CutPad
        | FootprintEditorMsg::PastePad
        | FootprintEditorMsg::SetPadsTool(..)
        | FootprintEditorMsg::ToolEscape
        | FootprintEditorMsg::AlignPads(..)
        | FootprintEditorMsg::SetName(..)
        | FootprintEditorMsg::RecomputeCourtyardOutline => view::apply(editor, msg),

        FootprintEditorMsg::ShowContextMenu { .. }
        | FootprintEditorMsg::CloseContextMenu
        | FootprintEditorMsg::ContextMenuOpenSubmenu(..)
        | FootprintEditorMsg::ContextMenuAction(..) => context_menu::apply(editor, msg),
        FootprintEditorMsg::ToggleActiveBarMenu(..)
        | FootprintEditorMsg::CloseActiveBarMenu
        | FootprintEditorMsg::ApplyFilterPreset(..)
        | FootprintEditorMsg::ToggleAllFilters
        | FootprintEditorMsg::CaptureFilterPreset
        | FootprintEditorMsg::ActiveBarToggleSnap(..)
        | FootprintEditorMsg::ActiveBarSetSnappingMode(..)
        | FootprintEditorMsg::ActiveBarSetSnapSubTab(..)
        | FootprintEditorMsg::ActiveBarRotateSelection
        | FootprintEditorMsg::ActiveBarFlipSelection
        | FootprintEditorMsg::ActiveBarNudgeSelection
        | FootprintEditorMsg::MoveByOpen
        | FootprintEditorMsg::MoveBySetX(..)
        | FootprintEditorMsg::MoveBySetY(..)
        | FootprintEditorMsg::MoveByConfirm
        | FootprintEditorMsg::MoveByCancel
        | FootprintEditorMsg::AlignOpen
        | FootprintEditorMsg::AlignSetHorizontal(..)
        | FootprintEditorMsg::AlignSetVertical(..)
        | FootprintEditorMsg::AlignConfirm
        | FootprintEditorMsg::AlignCancel
        | FootprintEditorMsg::ActiveBarAlignSelectionToGrid
        | FootprintEditorMsg::ActiveBarMoveOriginToGrid
        | FootprintEditorMsg::ActiveBarSelectAll
        | FootprintEditorMsg::ActiveBarClearSelection
        | FootprintEditorMsg::ActiveBarSetSketchTool(..) => active_bar::apply(editor, msg),
        FootprintEditorMsg::SketchParameters(m) => sketch::parameters::apply(editor, m),
        FootprintEditorMsg::SketchCanvas(msg) => sketch::canvas_values::apply(editor, msg),
        FootprintEditorMsg::SketchReference(msg) => sketch::reference::apply(editor, msg),
        FootprintEditorMsg::SketchSnap(snap) => {
            crate::library::editor::footprint::snap_menu::apply(editor, snap)
        }
        FootprintEditorMsg::PadLink(msg) => {
            let sketch = editor.primitive().sketch.clone();
            editor
                .gui
                .state
                .apply_pad_link(&mut editor.draft.content, msg, sketch.as_ref());
            editor.gui.canvas_cache.clear();
        }
        FootprintEditorMsg::SketchCloseGapRequested { keep, merge } => {
            sketch::close_gap::apply(editor, keep, merge)
        }
        FootprintEditorMsg::SketchAddFilletsRequested => sketch::add_fillets::apply(editor),
        FootprintEditorMsg::SketchProfileRolePicked { seed, role } => {
            sketch::profile_roles::apply(editor, seed, role)
        }
        // Either host answers it before this router (`pcb_dxf_sketch.rs`):
        // the file dialog and read are IO, the card is app state.
        FootprintEditorMsg::SketchImportDxfRequested => {}
        // The tab's host answers it (`dispatch/library/step_model.rs`): the
        // file dialog and read are IO, the refusals need the catalog.
        FootprintEditorMsg::StepModel(_) => {}
        FootprintEditorMsg::PadsMoveRequested { pads, dx, dy } => {
            pad_moves::move_pads(editor, &pads, dx, dy);
        }
        FootprintEditorMsg::PadsAlignRequested {
            pads,
            horizontal,
            vertical,
        } => {
            pad_moves::align_pads_on_axes(editor, &pads, horizontal, vertical);
        }
        FootprintEditorMsg::Renumber(msg) => renumber::apply(editor, msg),
        FootprintEditorMsg::GuidePlaced { x_mm, y_mm } => {
            if editor.gui.state.place_armed_guide((x_mm, y_mm)) {
                editor.gui.canvas_cache.clear();
            }
        }
    }
}

/// Translate the current pad selection by (dx, dy) mm, one undo step; a
/// no-op on an empty selection. The one-step nudge and Move Selection By
/// share it, and `footprint_move_pads` runs the same edit
/// ([`pad_moves::move_pads`]).
fn footprint_nudge_selection(editor: &mut crate::app::FootprintDocument, dx: f64, dy: f64) {
    let indices = editor.gui.state.selected_pad_indices(&editor.draft.content);
    pad_moves::move_pads(editor, &indices, dx, dy);
}

/// v0.24 Phase 1 (Track B) — message-kind classifier driving the
/// `push_history` decision in [`apply_footprint_primitive_edit`].
/// Returns `true` for messages that mutate persisted footprint /
/// sketch state (so undo can roll them back), `false` for pure UI
/// state (selection, cursor tracking, tool mode toggles, panel
/// pickers — these don't enter the history because rolling back a
/// "click happened here" doesn't make sense to the user).
///
/// Lean toward `true` when in doubt — extra history entries cost
/// memory but never break correctness; missing entries leave edits
/// unreversable.
fn mutates_footprint_state(msg: &FootprintEditorMsg) -> bool {
    use FootprintEditorMsg::*;
    match msg {
        // Pure UI state — selection / hover / cursor / tool mode.
        // These don't change persisted geometry and shouldn't enter
        // the history.
        CursorAt { .. }
        | ViewScaleChanged { .. }
        | SelectPad(_)
        | SelectPads(_)
        | SelectSilkF(_)
        | SelectLayerGraphics(_)
        | SelectBoxed { .. }
        | SetSelectionMode2d(_)
        | SelectAllOnLayer
        | LassoArm
        | LassoAddVertex { .. }
        | LassoCancel
        | LassoCommit
        | TouchingLineArm
        | TouchingLineFirst { .. }
        | TouchingLineCancel
        | TouchingLineCommit { .. }
        | SelectOverlapped
        | SelectNextOverlapped
        | SelectOffGridPads
        | SketchSelectMany(_)
        | ToggleLayer(_)
        | LayersShowAllClicked
        | LayersTopSideOnlyClicked
        | DrawLayerPicked(_)
        | SetPadsTool(_)
        | ToolEscape
        | ToggleActiveBarMenu(_)
        | CloseActiveBarMenu
        | ActiveBarToggleSnap(_)
        | ActiveBarSetSnappingMode(_)
        | ActiveBarSetSnapSubTab(_)
        | ActiveBarSelectAll
        | ActiveBarClearSelection
        | ActiveBarSetSketchTool(_)
        | SetMode(_)
        | SketchSetTool(_)
        | SketchLinetypePicked(_)
        // The exit set's UI state; Bake leaves like SetMode. The
        // confirmed discard is an edit (one undo step brings it back).
        | SketchBakePreviewToggled
        | SketchBakeRequested
        | SketchDiscardRequested
        | SketchDiscardCancelled
        | TogglePlacementPause
        | SketchToolEscape
        // v0.24 Track D — placement-input keypress messages mutate
        // only the transient `placement_input` overlay buffer; they
        // don't touch persisted geometry, so undo doesn't need them.
        | SketchPlacementInputChar(_)
        | SketchPlacementInputBackspace
        | SketchPlacementInputEnter
        | SketchPlacementInputEscape
        | SketchSelect { .. }
        | SketchDimensionInput(_)
        // #1047 — applying a finished drag solve records no undo step of
        // its own: the drag ticks that moved the sketch already did.
        | SketchSolved { .. }
        // #1685 — the redundancy findings of a solve that already baked.
        | RedundancyChecked { .. }
        | ToggleSelectionFilter(_)
        // Task 6 — filter preset apply/toggle/capture are UI-only
        // (they mutate `selection_filter` or the on-disk preset
        // list, never persisted footprint geometry), so they must
        // not enter the undo history like the other filter toggles
        // above.
        | ApplyFilterPreset(_)
        | ToggleAllFilters
        | CaptureFilterPreset
        | ToggleAutoFit
        | SelectActiveIdx(_)
        | ShowContextMenu { .. }
        | CloseContextMenu
        | ContextMenuOpenSubmenu(_)
        | ContextMenuAction(_)
        | FitConsumed { .. }
        | ZoomPillStepped { .. }
        | ZoomPillFitClicked
        // v0.26-E — clipboard ops handle their own push_history at
        // call site, so the snapshot-classifier here returns false
        // (Copy mutates nothing; Cut + Paste already snapshotted).
        | CopyPad
        | CutPad
        | PastePad
        // v0.14 — Align/Distribute/Spacing pushes its own snapshot
        // inside the handler, gated on a large-enough selection, so the
        // blanket pre-push here must NOT fire (it would double-stack the
        // history and snapshot even on a sub-2-pad no-op).
        | AlignPads(_)
        // v0.14 — "Move Selection by X, Y…" (nudge) likewise pushes its
        // own snapshot inside the handler, gated on a non-empty
        // selection. Keep it out of the blanket pre-push to avoid
        // double-stacking the history on an empty-selection no-op.
        | ActiveBarNudgeSelection
        // v0.14 — Move-By modal open/edit/cancel are pure UI state (the
        // typed buffers live on `move_by_modal`, not persisted
        // geometry); Confirm pushes its own snapshot inside the shared
        // `footprint_nudge_selection` helper, same as the one-step
        // nudge above, so it's classified alongside it here too.
        | MoveByOpen
        | MoveBySetX(_)
        | MoveBySetY(_)
        | MoveByConfirm
        | MoveByCancel
        // #370 — Align dialog open/edit/cancel are pure UI state (the
        // chosen ops live on `align_modal`, not persisted geometry);
        // Confirm pushes its OWN single snapshot inside the handler,
        // gated on a large-enough selection and at least one chosen
        // op — so keep every Align* variant out of the blanket
        // pre-push to avoid double-stacking / snapshotting a no-op.
        | AlignOpen
        | AlignSetHorizontal(_)
        | AlignSetVertical(_)
        | AlignConfirm
        | AlignCancel
        // #3013 — the commands' form of the two confirms: `pad_moves`
        // records the one step itself, only when a pad moves.
        | PadsMoveRequested { .. }
        | PadsAlignRequested { .. }
        // v0.14 — 3D Body mint pushes its own snapshot inside the
        // handler (unconditionally, unlike nudge). Keep it out of the
        // blanket pre-push to avoid double-stacking the history.
        | MintBody3d
        | MintExtrudedBody3d
        // v0.14 — Place Text Frame commits once, on release, with
        // the drag already resolved (no intermediate anchor-click
        // message reaches the dispatcher like Track's 2-click
        // gesture does). It pushes its own snapshot inside the
        // handler, so keep it out of the blanket pre-push.
        | AddTextFrame { .. }
        // v0.15 (#146) — Rotate / Flip / Align-to-grid / Move-origin-
        // to-grid each push their own snapshot inside the handler,
        // gated on an actual mutation (a selected pad, or a non-empty
        // pad list). The blanket pre-push must NOT fire here, or a
        // no-op invocation with nothing selected would stack an empty
        // undo entry and dirty the document.
        | ActiveBarRotateSelection
        | ActiveBarFlipSelection
        | ActiveBarAlignSelectionToGrid
        | ActiveBarMoveOriginToGrid
        // mockup row 192 — the pad link changes mode and selection only.
        | PadLink(_) => false,
        // The parameters table: typing records here; its other edits record
        // their own step, only when they change something.
        SketchParameters(m) => m.records_undo_step(),
        // The canvas values and menus record their own step for the edits
        // that change the sketch (`record_edit`), and none for UI state.
        SketchCanvas(_) => false,
        // Convert to reference, Make driving, Delete mirror: likewise.
        SketchReference(_) => false,
        // A board sketch's Snap ▾ board rows: snap switches, no geometry.
        SketchSnap(_) => false,
        // This pad / All pads records its own step (`record_edit`) when it
        // changes the sketch; Cancel changes nothing.
        PadScopeAnswered(_) => false,
        // Replace outline records its own step (`record_edit`); Keep
        // changes nothing. The name records its own step, coalesced.
        CustomShapeChangeAnswered(_) | SketchProfilePadNameEdited { .. } => false,
        // Close gap records its own step (`record_edit`), only when it joins.
        SketchCloseGapRequested { .. } => false,
        // Likewise, only when they change the sketch.
        SketchAddFilletsRequested | SketchProfileRolePicked { .. } => false,
        // Opens a file dialog; the import records its own step.
        SketchImportDxfRequested => false,
        // Attaching or removing a model records its own step, only when it
        // changes the footprint.
        StepModel(_) => false,
        // Each click and Apply record their own step; the rest is tool state.
        Renumber(_) => false,
        // Guides are session-only: placing one is no undo step (#2727).
        GuidePlaced { .. } => false,
        // The Mirror card's own state; its OK is `SketchMirrorApplied`.
        SketchMirrorCard(_) => false,
        // All other variants either add/remove/move geometry,
        // mutate pad attributes, or rebuild the sketch — they all
        // need a history snapshot.
        _ => true,
    }
}

#[cfg(test)]
mod align_geometry_tests {
    use super::apply_align;
    use crate::library::editor::footprint::state::AlignOp;

    /// Compare two centre lists with an absolute tolerance.
    fn approx_eq(a: &[(f64, f64)], b: &[(f64, f64)]) {
        assert_eq!(a.len(), b.len(), "length mismatch");
        for (i, (p, q)) in a.iter().zip(b.iter()).enumerate() {
            assert!(
                (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9,
                "centre {i} mismatch: got {p:?}, want {q:?}"
            );
        }
    }

    #[test]
    fn align_left_moves_all_x_to_min() {
        let pads = vec![(2.0, 0.0), (5.0, 1.0), (-1.0, 3.0)];
        let out = apply_align(&pads, AlignOp::Left, 1.0);
        // Every centre X → min (-1.0); Y untouched.
        approx_eq(&out, &[(-1.0, 0.0), (-1.0, 1.0), (-1.0, 3.0)]);
    }

    #[test]
    fn align_right_moves_all_x_to_max() {
        let pads = vec![(2.0, 0.0), (5.0, 1.0), (-1.0, 3.0)];
        let out = apply_align(&pads, AlignOp::Right, 1.0);
        approx_eq(&out, &[(5.0, 0.0), (5.0, 1.0), (5.0, 3.0)]);
    }

    #[test]
    fn align_top_bottom_move_y_only() {
        let pads = vec![(0.0, 2.0), (1.0, 8.0), (2.0, -4.0)];
        let top = apply_align(&pads, AlignOp::Top, 1.0);
        approx_eq(&top, &[(0.0, -4.0), (1.0, -4.0), (2.0, -4.0)]);
        let bottom = apply_align(&pads, AlignOp::Bottom, 1.0);
        approx_eq(&bottom, &[(0.0, 8.0), (1.0, 8.0), (2.0, 8.0)]);
    }

    #[test]
    fn center_h_v_align_to_mean() {
        let pads = vec![(0.0, 0.0), (4.0, 10.0)];
        let ch = apply_align(&pads, AlignOp::CenterH, 1.0);
        // mean X = 2.0
        approx_eq(&ch, &[(2.0, 0.0), (2.0, 10.0)]);
        let cv = apply_align(&pads, AlignOp::CenterV, 1.0);
        // mean Y = 5.0
        approx_eq(&cv, &[(0.0, 5.0), (4.0, 5.0)]);
    }

    #[test]
    fn distribute_h_equalises_gaps_and_keeps_extremes() {
        // Unevenly spaced: 0, 1, 9 → after distribute: 0, 4.5, 9.
        let pads = vec![(0.0, 0.0), (1.0, 0.0), (9.0, 0.0)];
        let out = apply_align(&pads, AlignOp::DistributeH, 1.0);
        approx_eq(&out, &[(0.0, 0.0), (4.5, 0.0), (9.0, 0.0)]);
        // Gaps are now equal.
        let g1 = out[1].0 - out[0].0;
        let g2 = out[2].0 - out[1].0;
        assert!((g1 - g2).abs() < 1e-9);
    }

    #[test]
    fn distribute_h_preserves_input_order_when_unsorted() {
        // Input not sorted by X; extremes (0 and 8) stay, middle (idx 0,
        // X=6) gets re-placed at the equal-gap slot for its rank.
        let pads = vec![(6.0, 0.0), (0.0, 0.0), (8.0, 0.0)];
        let out = apply_align(&pads, AlignOp::DistributeH, 1.0);
        // Ranks by X: idx1(0) → 0, idx0(6) → 4, idx2(8) → 8.
        approx_eq(&out, &[(4.0, 0.0), (0.0, 0.0), (8.0, 0.0)]);
    }

    #[test]
    fn distribute_v_equalises_gaps() {
        let pads = vec![(0.0, 0.0), (0.0, 2.0), (0.0, 10.0)];
        let out = apply_align(&pads, AlignOp::DistributeV, 1.0);
        approx_eq(&out, &[(0.0, 0.0), (0.0, 5.0), (0.0, 10.0)]);
    }

    #[test]
    fn increase_h_spacing_grows_span_by_step_times_gaps() {
        // 3 pads at x = 0, 5, 10; mean = 5; step = 1 → each of 2 gaps
        // grows by 1 → new span 12, centred on 5 → x = -1, 5, 11.
        let pads = vec![(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)];
        let out = apply_align(&pads, AlignOp::IncreaseHSpacing, 1.0);
        approx_eq(&out, &[(-1.0, 0.0), (5.0, 0.0), (11.0, 0.0)]);
    }

    #[test]
    fn decrease_h_spacing_shrinks_span() {
        // Inverse of the increase case: span 10 → 8, centred on 5.
        let pads = vec![(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)];
        let out = apply_align(&pads, AlignOp::DecreaseHSpacing, 1.0);
        approx_eq(&out, &[(1.0, 0.0), (5.0, 0.0), (9.0, 0.0)]);
    }

    #[test]
    fn decrease_spacing_clamps_at_zero_span() {
        // Over-contracting must not invert the order or go negative.
        let pads = vec![(0.0, 0.0), (1.0, 0.0)];
        // One gap, step huge → new span clamped to 0 → both at mean 0.5.
        let out = apply_align(&pads, AlignOp::DecreaseHSpacing, 100.0);
        approx_eq(&out, &[(0.5, 0.0), (0.5, 0.0)]);
    }

    #[test]
    fn increase_v_spacing_grows_vertical_span() {
        let pads = vec![(0.0, 0.0), (0.0, 5.0), (0.0, 10.0)];
        let out = apply_align(&pads, AlignOp::IncreaseVSpacing, 1.0);
        approx_eq(&out, &[(0.0, -1.0), (0.0, 5.0), (0.0, 11.0)]);
    }
}
