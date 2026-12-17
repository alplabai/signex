//! Minimal 3D-body mint helpers. No wgpu — the CPU preview3d pane reads
//! `Footprint::body_3d` directly, so populating it is immediately visible.
//! Real interactive 3D manipulation stays deferred (3D Viewer plan,
//! docs/internal/docs/PCB_3D_RENDER_PLAN.md).

use signex_library::primitive::footprint::{Body3D, BodyShape, Footprint};
use signex_sketch::baked_kinds::BakedKind;

/// "3D Body" — extrude the courtyard outline into a solid box. Height and
/// colours come from `Body3D::default()` (no magic constants).
pub fn mint_box_from_courtyard(fp: &mut Footprint) {
    // Body3D::default() is Extrude, grey, h = 1.0mm, z = 0.
    fp.body_3d = Body3D {
        shape: BodyShape::Extrude,
        outline: Some(fp.courtyard.clone()),
        ..Body3D::default()
    };
    // The outline is no longer the sketch's, so a body bake that finds no
    // closed profile keeps it.
    if let Some(sketch) = fp.sketch.as_mut() {
        sketch.record_baked(BakedKind::BodyOutline, false);
    }
}

/// "Extruded 3D Body" — extrude with no explicit outline so preview3d /
/// bake fall back to the fab outline (preview3d.rs:290 handles `None`).
pub fn mint_extruded_from_fab(fp: &mut Footprint) {
    fp.body_3d = Body3D {
        shape: BodyShape::Extrude,
        outline: None,
        ..Body3D::default()
    };
}
