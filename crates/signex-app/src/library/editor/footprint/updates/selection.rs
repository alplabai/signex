//! Footprint editor — selection update logic.
//!
//! Split out of `apply_footprint_primitive_edit` per ADR-0001 D1/D2.
//! `apply` is a thin router; each `FootprintEditorMsg` variant delegates
//! to one named per-action fn below (object→action, ADR-0001 D2).

use crate::library::editor::footprint::pad_to_sketch;
use crate::library::editor::footprint::state::FootprintContent;

use crate::library::messages::FootprintEditorMsg;

pub(super) fn apply(editor: &mut crate::app::FootprintDocument, msg: FootprintEditorMsg) {
    match msg {
        FootprintEditorMsg::SelectActiveIdx(idx) => select_active_idx(editor, idx),
        FootprintEditorMsg::ToggleSelectionFilter(kind) => toggle_selection_filter(editor, kind),
        FootprintEditorMsg::SelectSilkF(sel) => select_silk_f(editor, sel),
        FootprintEditorMsg::DeleteSilkF => delete_silk_f(editor),
        FootprintEditorMsg::MovePad {
            idx,
            x_mm,
            y_mm,
            with_selection,
        } => move_pad(editor, idx, (x_mm, y_mm), with_selection),
        FootprintEditorMsg::CursorAt {
            x_mm,
            y_mm,
            px_per_mm,
            offset_px,
        } => {
            cursor_at(editor, x_mm, y_mm, px_per_mm);
            editor.gui.state.view_offset_px = offset_px;
        }
        FootprintEditorMsg::ViewScaleChanged {
            px_per_mm,
            offset_px,
        } => {
            editor.gui.state.view_px_per_mm = px_per_mm;
            editor.gui.state.view_offset_px = offset_px;
        }
        FootprintEditorMsg::SelectPad(sel) => select_pad(editor, sel),
        FootprintEditorMsg::SelectPads(pads) => select_pads(editor, pads),
        FootprintEditorMsg::DeleteSelected => delete_selected(editor),
        FootprintEditorMsg::SetSelectionMode2d(mode) => set_selection_mode_2d(editor, mode),
        FootprintEditorMsg::SelectAllOnLayer => select_all_on_layer(editor),
        FootprintEditorMsg::LassoArm => lasso_arm(editor),
        FootprintEditorMsg::LassoAddVertex { x_mm, y_mm } => lasso_add_vertex(editor, x_mm, y_mm),
        FootprintEditorMsg::LassoCancel => lasso_cancel(editor),
        FootprintEditorMsg::LassoCommit => lasso_commit(editor),
        FootprintEditorMsg::TouchingLineArm => touching_line_arm(editor),
        FootprintEditorMsg::TouchingLineFirst { x_mm, y_mm } => {
            touching_line_first(editor, x_mm, y_mm)
        }
        FootprintEditorMsg::TouchingLineCancel => touching_line_cancel(editor),
        FootprintEditorMsg::TouchingLineCommit { x_mm, y_mm } => {
            touching_line_commit(editor, x_mm, y_mm)
        }
        FootprintEditorMsg::SelectOverlapped | FootprintEditorMsg::SelectNextOverlapped => {
            select_overlapped(editor, &msg)
        }
        FootprintEditorMsg::SelectOffGridPads => select_off_grid_pads(editor),
        _ => unreachable!("non-selection variant routed to selection::apply"),
    }
}

// v0.18.7 — switch the active footprint within the multi-
// footprint envelope. Resets the canvas pad list off the
// newly-active primitive, clears selection, refits the
// camera on the next frame so a different-sized footprint
// doesn't open at a stale zoom.
fn select_active_idx(editor: &mut crate::app::FootprintDocument, idx: usize) {
    let last = editor.draft.file.footprints.len().saturating_sub(1);
    let clamped = idx.min(last);
    if clamped == editor.draft.active_idx {
        return;
    }
    // The switch rebuilds the canvas state, which owns the pending solve.
    editor.settle_pending_solve();
    editor.draft.active_idx = clamped;
    editor.clear_edit_coalescing();
    // Re-derive the canvas-side state from the new active
    // primitive so pads / sketch / courtyard mirror what's
    // on disk for this footprint.
    editor.switch_to_active();
    editor.gui.canvas_cache.clear();
}

// v0.18.14 — Selection Filter pill toggle from the unified
// active bar. The panel-side equivalent
// (`PanelMsg::FpEditorToggleSelectionFilter`) routes through
// a dedicated handler in `handlers/dock/sch_library`; this
// arm covers the active-bar dispatch path.
fn toggle_selection_filter(
    editor: &mut crate::app::FootprintDocument,
    kind: crate::library::editor::footprint::state::SelectionFilterKind,
) {
    editor.gui.state.selection_filter.toggle(kind);
    editor.gui.canvas_cache.clear();
}

// v0.18.18 — silk-front graphic selection. Clears
// selected_pad symmetrically so the Properties panel
// doesn't try to render two selection-specific bodies at
// once.
fn select_silk_f(editor: &mut crate::app::FootprintDocument, sel: Option<usize>) {
    editor.gui.state.selected_silk_f = sel;
    if sel.is_some() {
        editor.gui.state.selected_pad = None;
        editor.gui.state.selected_layer_graphics.clear();
    }
    editor.gui.canvas_cache.clear();
}

// v0.18.18 — delete the selected silk-front graphic.
// No-op when nothing is selected. Updates `editor.dirty`
// and clears the selection state.
fn delete_silk_f(editor: &mut crate::app::FootprintDocument) {
    use crate::library::editor::footprint::state::silk_selection::{
        is_sketch_owned_silk, report_sketch_owned_silk,
    };
    if let Some(idx) = editor.gui.state.selected_silk_f {
        // #1718: a baked entry comes back with the next bake.
        if is_sketch_owned_silk(editor.primitive(), idx) {
            report_sketch_owned_silk(idx);
            return;
        }
        let primitive = editor.primitive_mut();
        if idx < primitive.silk_f.len() {
            primitive.silk_f.remove(idx);
            editor.mark_dirty();
        }
        // HI-25: shared selection-adjustment helper — keep
        // `selected_silk_f` valid against the new vec length
        // instead of clearing unconditionally.
        editor.gui.state.selected_silk_f =
            crate::library::editor::footprint::state::adjust_selection_after_remove(
                editor.gui.state.selected_silk_f,
                idx,
            );
    }
    editor.gui.canvas_cache.clear();
}

/// Pad `idx` goes to `to`; with `with_selection` and `idx` selected, the
/// rest of the selection follows by the same offset (#2726).
fn move_pad(
    editor: &mut crate::app::FootprintDocument,
    idx: usize,
    to: (f64, f64),
    with_selection: bool,
) {
    let Some(from) = editor
        .draft
        .content
        .pads
        .get(idx)
        .map(|pad| pad.position_mm)
    else {
        return;
    };
    let selected = editor.gui.state.selected_pad_indices(&editor.draft.content);
    let followers: Vec<usize> = if with_selection && selected.contains(&idx) {
        selected.into_iter().filter(|&i| i != idx).collect()
    } else {
        Vec::new()
    };
    editor.with_parts(|_, content, primitive| {
        content.move_pad(idx, to.0, to.1);
        content.nudge_pads(&followers, to.0 - from.0, to.1 - from.1);
        // v0.15 — mirror the move into the sketch.
        for i in std::iter::once(idx).chain(followers.iter().copied()) {
            if let Some(pad) = content.pads.get(i) {
                pad_to_sketch::mirror_move_pad_in_sketch(pad, primitive);
            }
        }
        FootprintContent::sync_pads_to_primitive(content, primitive);
    });
    editor.gui.canvas_cache.clear();
    editor.mark_dirty();
}

fn cursor_at(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64, px_per_mm: f32) {
    editor.gui.state.cursor_mm = Some((x_mm, y_mm));
    editor.gui.state.view_px_per_mm = px_per_mm;
}

fn select_pad(editor: &mut crate::app::FootprintDocument, sel: Option<usize>) {
    editor.gui.state.selected_pad = sel;
    // A pad click, or a click on nothing, ends a selection of graphics on
    // other layers (#3133).
    editor.gui.state.selected_layer_graphics.clear();
    // v0.27 — single-pad select replaces the multi-select
    // extras too. Multi-select uses FootprintSelectPads.
    editor.gui.state.selected_pads_extra.clear();
    // v0.27 — record the click position for Select
    // overlapped / Select next so the dropdown can find
    // the stack at the last-clicked location.
    if sel.is_some() {
        editor.gui.state.last_click_world_mm = editor.gui.state.cursor_mm;
    } else {
        crate::library::editor::footprint::sketch_mode::exit::end_outcome(editor);
    }
    // v0.18.18 — pad and silk selection are mutually
    // exclusive in the Properties panel; clear the silk
    // selection when a pad is picked.
    if sel.is_some() {
        editor.gui.state.selected_silk_f = None;
    }
    // v0.25 polish — clear verbatim numeric buffers on
    // selection change so a stale "0.1." buffer from one
    // pad doesn't follow the user to the next pad's input.
    editor.gui.state.numeric_buffers.clear();
    editor.gui.canvas_cache.clear();
}

fn select_pads(editor: &mut crate::app::FootprintDocument, mut pads: Vec<usize>) {
    // v0.27 — Altium-parity multi-select. Empty list = clear.
    // First entry becomes the primary (drives Properties);
    // rest land in `selected_pads_extra` for highlight only.
    // Dedupe so a sloppy caller passing [3, 3, 7] still gets
    // [3, 7] selected.
    pads.sort_unstable();
    pads.dedup();
    editor.gui.state.selected_layer_graphics.clear();
    if pads.is_empty() {
        editor.gui.state.selected_pad = None;
        editor.gui.state.selected_pads_extra.clear();
        crate::library::editor::footprint::sketch_mode::exit::end_outcome(editor);
    } else {
        editor.gui.state.selected_pad = Some(pads[0]);
        editor.gui.state.selected_pads_extra = pads[1..].to_vec();
        editor.gui.state.selected_silk_f = None;
        editor.gui.state.last_click_world_mm = editor.gui.state.cursor_mm;
    }
    editor.gui.state.numeric_buffers.clear();
    editor.gui.canvas_cache.clear();
}

fn delete_selected(editor: &mut crate::app::FootprintDocument) {
    // v0.27 — Delete walks the full multi-select set, not
    // just the primary `selected_pad`. Rubber-band + Ctrl-
    // click extras get the same treatment as the primary so
    // pressing Delete after a rubber-band sweep clears the
    // whole region. Sketch-mode entities use the sketch
    // dispatcher so the solver re-converges without dangling
    // constraints.
    use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
    use crate::library::editor::footprint::sketch_mode::SketchEdit;
    use crate::library::editor::footprint::state::EditorMode;

    let did_delete = editor.with_parts(|state, content, primitive| {
        let mut any = false;

        // Sketch-mode deletion — primary + secondary + extras.
        if state.mode == EditorMode::Sketch {
            use std::collections::HashSet;
            let mut seen: HashSet<signex_sketch::id::SketchEntityId> = HashSet::new();
            let mut victims: Vec<signex_sketch::id::SketchEntityId> = Vec::new();
            let push_unique = |id: signex_sketch::id::SketchEntityId,
                               vs: &mut Vec<signex_sketch::id::SketchEntityId>,
                               seen: &mut HashSet<_>| {
                if seen.insert(id) {
                    vs.push(id);
                }
            };
            if let Some(id) = state.selected_sketch.take() {
                push_unique(id, &mut victims, &mut seen);
            }
            if let Some(id) = state.selected_sketch_secondary.take() {
                push_unique(id, &mut victims, &mut seen);
            }
            let extras: Vec<_> = state.selected_sketch_extra.drain(..).collect();
            for id in extras {
                push_unique(id, &mut victims, &mut seen);
            }
            for id in victims {
                apply_sketch_edit_with_warnings(
                    state,
                    content,
                    primitive,
                    SketchEdit::DeleteEntity(id),
                );
                any = true;
            }
        }

        // Pads (always — rubber-band can also select pads).
        let mut pad_victims: Vec<usize> = Vec::new();
        if let Some(idx) = state.selected_pad {
            pad_victims.push(idx);
        }
        pad_victims.extend(state.selected_pads_extra.iter().copied());
        pad_victims.sort_unstable();
        pad_victims.dedup();
        // Remove highest-index first so earlier indices stay
        // valid through the loop.
        pad_victims.sort_unstable_by(|a, b| b.cmp(a));
        for idx in pad_victims {
            if let Some(pad) = content.pads.get(idx) {
                pad_to_sketch::mirror_delete_pad_from_sketch(pad, primitive);
            }
            state.delete_pad(content, idx);
            any = true;
        }
        state.selected_pads_extra.clear();
        FootprintContent::sync_pads_to_primitive(content, primitive);
        any
    });
    // #3133: the selected graphics on other layers go in the same step.
    let did_delete = super::layer_graphics::delete_selected(editor) || did_delete;
    if did_delete {
        editor.gui.canvas_cache.clear();
        editor.mark_dirty();
    }
}

fn set_selection_mode_2d(
    editor: &mut crate::app::FootprintDocument,
    mode: crate::library::editor::footprint::state::FpSelectionMode,
) {
    // v0.27 — active-bar Selection picker rows. The rubber-
    // band release picker reads this on commit so Inside /
    // Touching / Outside semantics apply.
    editor.gui.state.selection_mode_2d = mode;
    editor.gui.state.active_bar_menu = None;
}

fn select_all_on_layer(editor: &mut crate::app::FootprintDocument) {
    // v0.27 — multi-select every pad on the active layer.
    // Active layer = layer of the currently-selected pad,
    // or F.Cu when nothing is selected.
    let layer = editor
        .gui
        .state
        .selected_pad
        .and_then(|idx| editor.draft.content.pads.get(idx))
        .map(|p| p.primary_layer())
        .unwrap_or(crate::library::editor::footprint::layers::FpLayer::FCu);
    let mut matches: Vec<usize> = editor
        .draft
        .content
        .pads
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| {
            if p.primary_layer() == layer {
                Some(idx)
            } else {
                None
            }
        })
        .collect();
    if matches.is_empty() {
        editor.gui.state.selected_pad = None;
        editor.gui.state.selected_pads_extra.clear();
    } else {
        editor.gui.state.selected_pad = Some(matches.remove(0));
        editor.gui.state.selected_pads_extra = matches;
    }
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
}

fn lasso_arm(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.lasso_mode_active = true;
    editor.gui.state.lasso_vertices.clear();
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
}

fn lasso_add_vertex(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    if editor.gui.state.lasso_mode_active {
        editor.gui.state.lasso_vertices.push((x_mm, y_mm));
        editor.gui.canvas_cache.clear();
    }
}

fn lasso_cancel(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.lasso_mode_active = false;
    editor.gui.state.lasso_vertices.clear();
    editor.gui.canvas_cache.clear();
}

fn lasso_commit(editor: &mut crate::app::FootprintDocument) {
    // v0.27 — close the polygon, multi-select every pad whose
    // centre lies inside (even-odd ray casting). Anything
    // less than three vertices is a degenerate polygon and
    // commits as deselect-all so a stray click doesn't leave
    // the user stuck in lasso mode with no feedback.
    let verts: Vec<(f64, f64)> = std::mem::take(&mut editor.gui.state.lasso_vertices);
    editor.gui.state.lasso_mode_active = false;
    let in_poly = |px: f64, py: f64| -> bool {
        if verts.len() < 3 {
            return false;
        }
        let mut inside = false;
        let n = verts.len();
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = verts[i];
            let (xj, yj) = verts[j];
            let denom = yj - yi;
            if denom.abs() < 1e-10 {
                j = i;
                continue;
            }
            let intersect = ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / denom + xi);
            if intersect {
                inside = !inside;
            }
            j = i;
        }
        inside
    };
    let mut hits: Vec<usize> = editor
        .draft
        .content
        .pads
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| {
            if in_poly(p.position_mm.0, p.position_mm.1) {
                Some(idx)
            } else {
                None
            }
        })
        .collect();
    if hits.is_empty() {
        editor.gui.state.selected_pad = None;
        editor.gui.state.selected_pads_extra.clear();
    } else {
        editor.gui.state.selected_pad = Some(hits.remove(0));
        editor.gui.state.selected_pads_extra = hits;
    }
    editor.gui.canvas_cache.clear();
}

fn touching_line_arm(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.touching_line_active = true;
    editor.gui.state.touching_line_first = None;
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
}

fn touching_line_first(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    if editor.gui.state.touching_line_active {
        editor.gui.state.touching_line_first = Some((x_mm, y_mm));
        editor.gui.canvas_cache.clear();
    }
}

fn touching_line_cancel(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.touching_line_active = false;
    editor.gui.state.touching_line_first = None;
    editor.gui.canvas_cache.clear();
}

fn touching_line_commit(editor: &mut crate::app::FootprintDocument, x_mm: f64, y_mm: f64) {
    // v0.27 — Touching Line: every pad whose bbox is
    // intersected by the segment from `touching_line_first`
    // → (x_mm, y_mm) becomes selected. Liang-Barsky-style
    // segment-vs-AABB clip.
    let Some((sx, sy)) = editor.gui.state.touching_line_first.take() else {
        editor.gui.state.touching_line_active = false;
        editor.gui.canvas_cache.clear();
        return;
    };
    editor.gui.state.touching_line_active = false;
    let dx = x_mm - sx;
    let dy = y_mm - sy;
    let segment_hits_aabb = |xmin: f64, ymin: f64, xmax: f64, ymax: f64| -> bool {
        // Both endpoints inside?
        let inside = |x: f64, y: f64| -> bool { x >= xmin && x <= xmax && y >= ymin && y <= ymax };
        if inside(sx, sy) || inside(x_mm, y_mm) {
            return true;
        }
        // Liang-Barsky parametric clip in [0, 1].
        let mut t_enter = 0.0_f64;
        let mut t_exit = 1.0_f64;
        let p = [-dx, dx, -dy, dy];
        let q = [sx - xmin, xmax - sx, sy - ymin, ymax - sy];
        for i in 0..4 {
            if p[i].abs() < 1e-12 {
                if q[i] < 0.0 {
                    return false;
                }
            } else {
                let t = q[i] / p[i];
                if p[i] < 0.0 {
                    if t > t_exit {
                        return false;
                    }
                    if t > t_enter {
                        t_enter = t;
                    }
                } else {
                    if t < t_enter {
                        return false;
                    }
                    if t < t_exit {
                        t_exit = t;
                    }
                }
            }
        }
        t_enter <= t_exit
    };
    let mut hits: Vec<usize> = editor
        .draft
        .content
        .pads
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| {
            // Rotated AABB, same as rubber-band select. Against
            // the un-rotated box a turned pad is scored on
            // copper it does not occupy, and missed on copper it
            // does — the hit-test defect, one message over.
            let (x0, y0, x1, y1) = p.rotated_aabb_mm();
            if segment_hits_aabb(x0, y0, x1, y1) {
                Some(idx)
            } else {
                None
            }
        })
        .collect();
    if hits.is_empty() {
        editor.gui.state.selected_pad = None;
        editor.gui.state.selected_pads_extra.clear();
    } else {
        editor.gui.state.selected_pad = Some(hits.remove(0));
        editor.gui.state.selected_pads_extra = hits;
    }
    editor.gui.canvas_cache.clear();
}

// v0.27 — Cycle through pads stacked at the most recent click world
// position. `SelectOverlapped` goes to the previous pad in z-order;
// `SelectNextOverlapped` advances. Without a recorded click position
// there's no stack to cycle, so the action is a silent no-op.
fn select_overlapped(editor: &mut crate::app::FootprintDocument, msg: &FootprintEditorMsg) {
    let forward = matches!(msg, FootprintEditorMsg::SelectNextOverlapped);
    let Some((wx, wy)) = editor.gui.state.last_click_world_mm else {
        editor.gui.state.active_bar_menu = None;
        return;
    };
    let stack: Vec<usize> = editor
        .draft
        .content
        .pads
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| {
            if p.contains_mm(wx, wy) {
                Some(idx)
            } else {
                None
            }
        })
        .collect();
    if stack.is_empty() {
        editor.gui.state.active_bar_menu = None;
        return;
    }
    // Pick next/prev relative to the current primary selection.
    let cur_pos = editor
        .gui
        .state
        .selected_pad
        .and_then(|s| stack.iter().position(|&i| i == s));
    let next_idx = match cur_pos {
        Some(p) => {
            if forward {
                (p + 1) % stack.len()
            } else {
                (p + stack.len() - 1) % stack.len()
            }
        }
        None => 0,
    };
    editor.gui.state.selected_pad = Some(stack[next_idx]);
    editor.gui.state.selected_pads_extra.clear();
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
}

fn select_off_grid_pads(editor: &mut crate::app::FootprintDocument) {
    // v0.27 — pads whose centre falls between grid steps.
    // The active grid step lives on snap_options; defaults
    // to 1 mm. Tolerance is 1% of the step so pads exactly
    // on the grid (with floating-point noise) don't
    // false-positive.
    let step = editor.gui.state.snap_options.grid_step_mm.max(1e-6);
    let tol = step * 0.01;
    // Counted from the active grid's origin (#3284).
    let (ox, oy) = editor.gui.state.grid_lattice_origin_mm();
    let on_grid = |v: f64, from: f64| -> bool {
        let r = crate::library::editor::footprint::snap::on_grid(v, from, step);
        (v - r).abs() <= tol
    };
    let mut matches: Vec<usize> = editor
        .draft
        .content
        .pads
        .iter()
        .enumerate()
        .filter_map(|(idx, p)| {
            let (x, y) = p.position_mm;
            if !on_grid(x, ox) || !on_grid(y, oy) {
                Some(idx)
            } else {
                None
            }
        })
        .collect();
    if matches.is_empty() {
        editor.gui.state.selected_pad = None;
        editor.gui.state.selected_pads_extra.clear();
    } else {
        editor.gui.state.selected_pad = Some(matches.remove(0));
        editor.gui.state.selected_pads_extra = matches;
    }
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
}
