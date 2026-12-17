//! Post-solve "reverse mirror" helpers — when a solver run rewrites
//! a sketch parameter (e.g. via the parameter table), these helpers
//! propagate the resolved value back into the literal pad-stack
//! geometry so the canvas + Pads-mode Properties stay in sync.
//!
//! All helpers follow the same defensive pattern: skip pads whose
//! shape doesn't carry the relevant binding, and silently early-out
//! when the bound parameter isn't present in `resolved`.

use std::collections::HashMap;

use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::SketchData;

use super::super::state::{EditorPad, FootprintContent};
use super::anchors::{
    CHAMFER_ANCHOR_KEYS, chamfer_anchor_positions, oval_positions, round_rect_anchor_positions,
    round_rect_centre_positions,
};
use super::helpers::{EntityIndex, entity_index, set_point_xy_indexed};

/// v0.24 Phase 3 (Track A4) — RoundRect: re-derive the
/// `EditorPad.stack.corner_radius_pct` value from the live
/// `corner_r_<slug>` parameter in `resolved`.
pub fn mirror_solve_to_pad_stack(content: &mut FootprintContent, resolved: &HashMap<String, f64>) {
    for pad in content.pads.iter_mut() {
        let Some(parameter_name) = pad.shape_params.get("corner_r") else {
            continue;
        };
        let Some(corner_r_mm) = resolved.get(parameter_name).copied() else {
            tracing::warn!(
                target: "signex::v024",
                "mirror_solve_to_pad_stack: parameter {parameter_name} missing from resolved \
                 map; skipping pad {}",
                pad.number
            );
            continue;
        };
        let min_dim = pad.size_mm.0.min(pad.size_mm.1);
        if min_dim <= f64::EPSILON {
            tracing::warn!(
                target: "signex::v024",
                "mirror_solve_to_pad_stack: pad {} has zero/negative min dimension; skipping",
                pad.number
            );
            continue;
        }
        // ratio = corner_r / min(W,H) ∈ [0..0.5]; pct = ratio * 100.
        // A radius_ratio > 0.5 is geometrically degenerate so the
        // mirror caps the surfaced value at 50.
        let pct = (corner_r_mm / min_dim) * 100.0;
        pad.stack.corner_radius_pct = Some(pct.clamp(0.0, 50.0));
    }
}

/// v0.25 polish — Oval reverse-mirror: when the user edits
/// `width_<slug>` or `height_<slug>` from the Properties panel, the
/// resolved value should also propagate back to `pad.size_mm`.
pub fn mirror_solve_to_oval_size(content: &mut FootprintContent, resolved: &HashMap<String, f64>) {
    for pad in content.pads.iter_mut() {
        let Some(width_param) = pad.shape_params.get("width") else {
            continue;
        };
        let Some(height_param) = pad.shape_params.get("height") else {
            continue;
        };
        let Some(w) = resolved.get(width_param).copied() else {
            tracing::warn!(
                target: "signex::v025",
                "mirror_solve_to_oval_size: width parameter {width_param} missing \
                 from resolved map; skipping pad {}",
                pad.number
            );
            continue;
        };
        let Some(h) = resolved.get(height_param).copied() else {
            tracing::warn!(
                target: "signex::v025",
                "mirror_solve_to_oval_size: height parameter {height_param} missing \
                 from resolved map; skipping pad {}",
                pad.number
            );
            continue;
        };
        if w <= f64::EPSILON || h <= f64::EPSILON {
            tracing::warn!(
                target: "signex::v025",
                "mirror_solve_to_oval_size: pad {} resolved to non-positive size \
                 ({w}, {h}); skipping",
                pad.number
            );
            continue;
        }
        pad.size_mm = (w, h);
    }
}

/// v0.24 Track A6 — Chamfered pads: re-derive the chamfer anchor
/// Point coordinates from the resolved `chamfer_len_<slug>` parameter.
pub fn mirror_solve_to_chamfer_anchors(
    content: &FootprintContent,
    sketch: &mut SketchData,
    resolved: &HashMap<String, f64>,
) {
    let index = entity_index(sketch);
    for pad in content.pads.iter() {
        let Some(parameter_name) = pad.shape_params.get("chamfer_len") else {
            continue;
        };
        let Some(chamfer_len_mm) = resolved.get(parameter_name).copied() else {
            tracing::warn!(
                target: "signex::v024",
                "mirror_solve_to_chamfer_anchors_with_sketch: parameter {parameter_name} \
                 missing from resolved map; skipping pad {}",
                pad.number
            );
            continue;
        };
        let (w, h) = pad.size_mm;
        let r = chamfer_len_mm.max(0.0).min(w.min(h) / 2.0);

        // Derived in the pad frame off `bbox_mm`; every anchor goes back
        // out through the pad's rotation before it is written, or a
        // solver run silently un-rotates geometry that `mint` placed
        // turned.
        let positions = chamfer_anchor_positions(pad.bbox_mm(), r);
        for ((key1, key2), [pos1, pos2]) in CHAMFER_ANCHOR_KEYS.into_iter().zip(positions) {
            move_anchor_via_sidecar(
                pad,
                sketch,
                &index,
                key1,
                pad.local_to_world_mm(pos1.0, pos1.1),
            );
            move_anchor_via_sidecar(
                pad,
                sketch,
                &index,
                key2,
                pad.local_to_world_mm(pos2.0, pos2.1),
            );
        }
    }
}

/// v0.24 Phase 6 — RoundRect: rewrite the per-corner Arc-centre
/// Point + the two adjacent anchor Points so the rendered geometry
/// matches the resolved radius.
pub fn mirror_solve_to_round_rect_geometry(
    content: &FootprintContent,
    sketch: &mut SketchData,
    resolved: &HashMap<String, f64>,
) {
    let index = entity_index(sketch);
    for pad in content.pads.iter() {
        let Some(shared_param) = pad.shape_params.get("corner_r") else {
            continue;
        };
        let Some(shared_r) = resolved.get(shared_param).copied() else {
            tracing::warn!(
                target: "signex::v024",
                "mirror_solve_to_round_rect_geometry: shared parameter \
                 {shared_param} missing from resolved map; skipping pad {}",
                pad.number
            );
            continue;
        };
        let bbox = pad.bbox_mm();
        let (w, h) = pad.size_mm;
        let half_min = w.min(h) / 2.0;

        let arc_keys: [&str; 4] = [
            "corner_r_ne_arc",
            "corner_r_se_arc",
            "corner_r_sw_arc",
            "corner_r_nw_arc",
        ];
        let per_corner_keys: [&str; 4] =
            ["corner_r_ne", "corner_r_se", "corner_r_sw", "corner_r_nw"];

        for (idx, (arc_key, per_corner_key)) in
            arc_keys.iter().zip(per_corner_keys.iter()).enumerate()
        {
            // Per-corner override wins if present (Phase 3 A3 unlink).
            let r = if let Some(per_corner_param) = pad.shape_params.get(*per_corner_key) {
                resolved.get(per_corner_param).copied().unwrap_or(shared_r)
            } else {
                shared_r
            };
            let r = r.max(0.0).min(half_min);

            let Some(arc_id) = sidecar_to_id(pad, arc_key) else {
                continue;
            };

            // Read the Arc's three Point references — they didn't move,
            // only their target coordinates change.
            let Some(&arc_at) = index.get(&arc_id) else {
                continue;
            };
            let EntityKind::Arc {
                center, start, end, ..
            } = sketch.entities[arc_at].kind
            else {
                continue;
            };

            // Pad-frame positions, taken back out through `rotation_deg` —
            // `mint` places these turned, so re-deriving them axis-aligned
            // here would un-rotate the arcs on the next solve.
            let anchors = round_rect_anchor_positions(bbox, r);
            let centres = round_rect_centre_positions(bbox, r);
            for (point, local) in [
                (center, centres[idx]),
                (start, anchors[2 * idx]),
                (end, anchors[2 * idx + 1]),
            ] {
                let (x, y) = pad.local_to_world_mm(local.0, local.1);
                set_point_xy_indexed(sketch, &index, point, x, y);
            }
        }
    }
}

/// v0.24 Phase 6 — Oval: rewrite the 4 anchor Points + 2 arc-centre
/// Points based on the resolved width / height parameters.
pub fn mirror_solve_to_oval_geometry(
    content: &FootprintContent,
    sketch: &mut SketchData,
    resolved: &HashMap<String, f64>,
) {
    let index = entity_index(sketch);
    for pad in content.pads.iter() {
        let Some(width_param) = pad.shape_params.get("width") else {
            continue;
        };
        let Some(height_param) = pad.shape_params.get("height") else {
            continue;
        };
        let Some(width_mm) = resolved.get(width_param).copied() else {
            continue;
        };
        let Some(height_mm) = resolved.get(height_param).copied() else {
            continue;
        };

        let wide = width_mm >= height_mm;
        let inset = (width_mm.max(height_mm) - width_mm.min(height_mm)) / 2.0;

        // Pad-frame → world on every derived point; see the chamfer /
        // round-rect mirrors above.
        let (anchors, centres) = oval_positions(pad.bbox_mm(), wide, inset);
        for (idx, (x, y)) in anchors.into_iter().enumerate() {
            let target = pad.local_to_world_mm(x, y);
            move_anchor_via_sidecar(pad, sketch, &index, &format!("oval_anchor_{idx}"), target);
        }
        for (idx, (x, y)) in centres.into_iter().enumerate() {
            let target = pad.local_to_world_mm(x, y);
            move_anchor_via_sidecar(pad, sketch, &index, &format!("oval_centre_{idx}"), target);
        }
    }
}

/// Resolve a `pad.shape_params[key]` UUID-slug sidecar into a
/// `SketchEntityId`. Returns `None` when the key is absent or its
/// value isn't a valid UUID.
fn sidecar_to_id(pad: &EditorPad, key: &str) -> Option<SketchEntityId> {
    super::sidecar_id(pad.shape_params.get(key)?)
}

/// Look up an anchor by sidecar key and reposition the matching
/// Point. Silently no-ops when the sidecar key is absent / unparseable
/// or the entity isn't a Point.
fn move_anchor_via_sidecar(
    pad: &EditorPad,
    sketch: &mut SketchData,
    index: &EntityIndex,
    key: &str,
    target: (f64, f64),
) {
    if let Some(id) = sidecar_to_id(pad, key) {
        set_point_xy_indexed(sketch, index, id, target.0, target.1);
    }
}
