//! Integration tests for the v0.13 sketch → footprint pad bake.
//!
//! Phase 7 Task 7.1 + 7.2 of the SKETCH_MODE_v0.13_PLAN. Each test
//! constructs a small `SketchData` inline, runs the solver to produce
//! a `FullSolveOutput`, then bakes via `signex_bake::bake_pads`
//! / `bake_arrays` and asserts the resulting `LibPad` set.
//!
//! Cleanroom: no third-party constraint-solver, footprint-generator,
//! or numerical-library source consulted.

use std::collections::HashMap;

use signex_bake::{BakeWarning, bake_arrays, bake_pads};
use signex_library::primitive::footprint::{
    LayerId, Pad as LibPad, PadKind as LibPadKind, PadShape as LibPadShape,
};
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{
    ChamferedCorners, DrillSpec, PadAttr, PadKind, PadShape, PadSide, PasteAperturePattern,
};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::error::SketchError;
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::Solver;
use signex_sketch::solver::residual::ResolvedParams;

// ─────────────────────────────────────────────────────────────────────
// Inline sketch builder — no shared `tests/common/` for this crate.
// ─────────────────────────────────────────────────────────────────────

struct Sketch {
    data: SketchData,
    plane: PlaneId,
}

impl Sketch {
    fn new() -> Self {
        let plane = Plane {
            id: PlaneId::new(),
            kind: PlaneKind::BoardTop,
        };
        let mut data = SketchData::default();
        let plane_id = plane.id;
        data.planes.push(plane);
        Self {
            data,
            plane: plane_id,
        }
    }

    /// Add a Point and return its ID. The `pad` attr can be attached
    /// afterwards by writing into `data.entities[idx].pad`.
    fn add_point(&mut self, x: f64, y: f64) -> SketchEntityId {
        let id = SketchEntityId::new();
        self.data
            .entities
            .push(Entity::new(id, self.plane, EntityKind::Point { x, y }));
        id
    }

    /// Mutate the most-recently-added entity (or the entity with `id`)
    /// to attach the given `PadAttr`.
    fn attach_pad(&mut self, id: SketchEntityId, pad: PadAttr) {
        let e = self
            .data
            .entities
            .iter_mut()
            .find(|e| e.id == id)
            .expect("attach_pad: entity not found");
        e.pad = Some(pad);
    }

    /// Set the construction flag on the entity with `id`.
    fn set_construction(&mut self, id: SketchEntityId, value: bool) {
        let e = self
            .data
            .entities
            .iter_mut()
            .find(|e| e.id == id)
            .expect("set_construction: entity not found");
        e.construction = value;
    }
}

// ─────────────────────────────────────────────────────────────────────
// Helpers for building common PadAttr fixtures.
// ─────────────────────────────────────────────────────────────────────

fn smd_rect_pad(number: &str, w: &str, h: &str) -> PadAttr {
    PadAttr {
        number: number.into(),
        kind: PadKind::Smd,
        side: PadSide::Top,
        shape: PadShape::Rect,
        size_x_expr: w.into(),
        size_y_expr: h.into(),
        rotation_expr: None,
        offset_x_expr: None,
        offset_y_expr: None,
        drill: None,
        mask_margin_expr: None,
        paste_margin_expr: None,
        paste_apertures: PasteAperturePattern::Single,
        ..PadAttr::default()
    }
}

fn solve(sketch: &SketchData) -> signex_sketch::solver::FullSolveOutput {
    let solver = Solver::default();
    solver
        .solve(sketch, &ResolvedParams::new())
        .expect("solve must succeed for these test fixtures")
}

fn approx_eq(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() < eps
}

fn has_layer(pad: &LibPad, name: &str) -> bool {
    pad.layers.iter().any(|l| l.as_str() == name)
}

// ─────────────────────────────────────────────────────────────────────
// Test 1 — basic SMD rect pad on the top side.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_smd_rect_pad() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    s.attach_pad(p, smd_rect_pad("1", "1.0mm", "0.5mm"));

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake_pads ok");

    assert_eq!(out.len(), 1);
    let pad = &out[0];
    assert_eq!(pad.kind, LibPadKind::Smd);
    assert_eq!(pad.shape, LibPadShape::Rect);
    assert!(approx_eq(pad.size[0], 1.0, 1e-9));
    assert!(approx_eq(pad.size[1], 0.5, 1e-9));
    assert!(approx_eq(pad.position[0], 0.0, 1e-9));
    assert!(approx_eq(pad.position[1], 0.0, 1e-9));
    assert!(has_layer(pad, "Top Layer"));
    assert!(has_layer(pad, "Top Solder"));
    assert!(has_layer(pad, "Top Paste"));
    assert_eq!(pad.layers.len(), 3);
    assert!(pad.drill.is_none());
}

// ─────────────────────────────────────────────────────────────────────
// Test 2 — Round pad with parametric size.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_round_pad_with_param_size() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "= pad_w", "= pad_w");
    pad.shape = PadShape::Round;
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut params = HashMap::new();
    params.insert("pad_w".to_string(), 0.6);

    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &params, &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 1);
    assert_eq!(out[0].shape, LibPadShape::Round);
    assert!(approx_eq(out[0].size[0], 0.6, 1e-9));
    assert!(approx_eq(out[0].size[1], 0.6, 1e-9));
}

// ─────────────────────────────────────────────────────────────────────
// Test 3 — THT pad with round drill, side=All.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_tht_pad_with_drill() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "1.5mm", "1.5mm");
    pad.kind = PadKind::Tht;
    pad.side = PadSide::All;
    pad.shape = PadShape::Round;
    pad.drill = Some(DrillSpec {
        diameter_expr: "0.8mm".into(),
        slot_length_expr: None,
        plated: true,
    });
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 1);
    let pad = &out[0];
    assert_eq!(pad.kind, LibPadKind::Tht);
    let drill = pad.drill.as_ref().expect("drill present");
    assert!(approx_eq(drill.diameter, 0.8, 1e-9));
    assert!(drill.slot_length.is_none());

    // THT layers: F+B copper + F+B mask, no paste.
    assert!(has_layer(pad, "Top Layer"));
    assert!(has_layer(pad, "Bottom Layer"));
    assert!(has_layer(pad, "Top Solder"));
    assert!(has_layer(pad, "Bottom Solder"));
    assert!(!has_layer(pad, "Top Paste"));
    assert!(!has_layer(pad, "Bottom Paste"));
    assert_eq!(pad.layers.len(), 4);
}

// ─────────────────────────────────────────────────────────────────────
// Test 4 — NPT mounting hole — mask only, no copper.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_npt_hole_pad() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("MOUNT", "3.5mm", "3.5mm");
    pad.kind = PadKind::NptHole;
    pad.shape = PadShape::Round;
    pad.drill = Some(DrillSpec {
        diameter_expr: "3.2mm".into(),
        slot_length_expr: None,
        plated: false,
    });
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 1);
    let pad = &out[0];
    assert_eq!(pad.kind, LibPadKind::NptHole);
    assert!(!has_layer(pad, "Top Layer"));
    assert!(!has_layer(pad, "Bottom Layer"));
    assert!(has_layer(pad, "Top Solder"));
    assert!(has_layer(pad, "Bottom Solder"));
    assert_eq!(pad.layers.len(), 2);
}

// ─────────────────────────────────────────────────────────────────────
// Test 5 — Fiducial without mask_margin defaults to 1.0mm.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_fiducial_default_mask_margin() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("FID1", "1.0mm", "1.0mm");
    pad.kind = PadKind::Fiducial;
    pad.shape = PadShape::Round;
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 1);
    let pad = &out[0];
    assert_eq!(pad.kind, LibPadKind::Fiducial, "v0.14: native Fiducial");
    assert_eq!(pad.shape, LibPadShape::Round);
    assert_eq!(pad.solder_mask_margin, Some(1.0));
    assert!(pad.paste_margin.is_none());
    assert!(pad.drill.is_none());
    // Top Fiducial: Top Layer + Top Solder, no paste, no bottom.
    assert!(has_layer(pad, "Top Layer"));
    assert!(has_layer(pad, "Top Solder"));
    assert!(!has_layer(pad, "Top Paste"));
    assert!(!has_layer(pad, "Bottom Layer"));
    assert_eq!(pad.layers.len(), 2);
}

// ─────────────────────────────────────────────────────────────────────
// Test 6 — Castellated bakes as a native LibPadKind::Castellated (v0.14).
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_castellated_native() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("E1", "1.5mm", "1.0mm");
    pad.kind = PadKind::Castellated;
    pad.side = PadSide::All;
    pad.shape = PadShape::RoundRect {
        radius_ratio_expr: "0.25".into(),
    };
    pad.drill = Some(DrillSpec {
        diameter_expr: "0.6mm".into(),
        slot_length_expr: None,
        plated: true,
    });
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 1);
    let pad = &out[0];
    assert_eq!(
        pad.kind,
        LibPadKind::Castellated,
        "v0.14: native Castellated"
    );
    let drill = pad.drill.as_ref().expect("drill present");
    assert!(approx_eq(drill.diameter, 0.6, 1e-9));
    // Castellated reuses the THT layer pattern (no paste).
    assert!(has_layer(pad, "Top Layer"));
    assert!(has_layer(pad, "Bottom Layer"));
    assert!(has_layer(pad, "Top Solder"));
    assert!(has_layer(pad, "Bottom Solder"));
    assert!(!has_layer(pad, "Top Paste"));
    // No warning anymore — variant is native in v0.14.
    assert!(
        warnings.is_empty(),
        "v0.14 should not warn on Castellated; got {warnings:?}"
    );
}

// ─────────────────────────────────────────────────────────────────────
// Test 7 — Chamfered shape bakes natively as LibPadShape::Chamfered (v0.14).
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_chamfered_native() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "1.0mm", "0.5mm");
    pad.shape = PadShape::Chamfered {
        chamfer_ratio_expr: "0.2".into(),
        corners: ChamferedCorners::ALL,
    };
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 1);
    match out[0].shape {
        LibPadShape::Chamfered {
            chamfer_ratio,
            corners,
        } => {
            assert!(approx_eq(chamfer_ratio, 0.2, 1e-9));
            assert!(
                corners.top_left
                    && corners.top_right
                    && corners.bottom_left
                    && corners.bottom_right
            );
        }
        ref other => panic!("expected Chamfered, got {other:?}"),
    }
    // No warning anymore — variant is native in v0.14.
    assert!(
        warnings.is_empty(),
        "v0.14 should not warn on Chamfered; got {warnings:?}"
    );
}

/// A chamfer ratio carrying a physical unit is an error, not a silent
/// clamp: `"20um"` used to bake `chamfer_ratio == 0.5` with no warning.
#[test]
fn bake_chamfered_rejects_united_ratio() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "1.0mm", "0.5mm");
    pad.shape = PadShape::Chamfered {
        chamfer_ratio_expr: "20um".into(),
        corners: ChamferedCorners::ALL,
    };
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    match bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings) {
        Err(SketchError::Unit(_)) => {}
        other => panic!("expected SketchError::Unit, got {other:?}"),
    }
}

// ─────────────────────────────────────────────────────────────────────
// Test 8 — Paste Grid pattern warns and falls back to Single.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_paste_grid_warns_and_falls_back_to_single() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("EP", "3.0mm", "3.0mm");
    pad.paste_apertures = PasteAperturePattern::Grid {
        nx_expr: "3".into(),
        ny_expr: "3".into(),
        coverage_expr: "0.6".into(),
    };
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    // One pad, single aperture — exactly as if PasteAperturePattern::Single.
    assert_eq!(out.len(), 1);
    assert!(has_layer(&out[0], "Top Paste"));
    assert!(
        warnings
            .iter()
            .any(|w| matches!(w, BakeWarning::PasteGridIgnored { .. })),
        "expected Grid warning, got {warnings:?}"
    );
}

// ─────────────────────────────────────────────────────────────────────
// Test 9 — construction=true entities are skipped.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_construction_entities_skipped() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    s.attach_pad(p, smd_rect_pad("1", "1.0mm", "1.0mm"));
    s.set_construction(p, true);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert!(out.is_empty(), "construction entity must not bake");
    // No warning needed — construction skip is silent.
}

// ─────────────────────────────────────────────────────────────────────
// Test 9b — construction entities with closed-profile attrs do NOT
// emit "v0.14 deferred" warnings. Construction entities are scaffold
// and never produce baked geometry, so warning about their bake-attrs
// would be misleading noise.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_construction_entity_with_silk_attr_emits_no_warning() {
    use signex_sketch::attr::SilkAttr;
    use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    // Tag with a SilkAttr (would normally trigger a "v0.14 feature"
    // warning) AND mark as construction. The construction flag should
    // win — no warning should appear.
    {
        let e = s.data.entities.iter_mut().find(|e| e.id == p).unwrap();
        e.silk = Some(SilkAttr {
            layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        });
    }
    s.set_construction(p, true);

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert!(out.is_empty(), "construction entity must not bake to a pad");
    assert!(
        warnings.is_empty(),
        "construction entity must not emit v0.14-deferred warnings; got {warnings:?}"
    );
}

#[test]
fn bake_non_construction_entity_with_silk_attr_no_longer_warns_in_v014() {
    // v0.14: silk bake moved to crate::silk; pad.rs no longer warns
    // about SilkAttr — the dispatcher invokes bake_silk separately.
    use signex_sketch::attr::SilkAttr;
    use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    s.attach_pad(p, smd_rect_pad("1", "1.0mm", "1.0mm"));
    {
        let e = s.data.entities.iter_mut().find(|e| e.id == p).unwrap();
        e.silk = Some(SilkAttr {
            layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        });
    }

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 1, "pad still bakes");
    assert!(
        warnings.is_empty(),
        "v0.14: pad.rs must not warn on SilkAttr (silk bake lives in crate::silk now); got {warnings:?}"
    );
}

// ─────────────────────────────────────────────────────────────────────
// Test 10 — LinearArray with count=3, dx=1mm, dy=0 → 3 pads on x axis.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_linear_array_3_pads_along_x() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    s.attach_pad(p, smd_rect_pad("0", "1.0mm", "0.5mm"));

    s.data.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source: p,
            count_expr: "3".into(),
            dx_expr: "1mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::LinearIncrement {
            start_expr: "1".into(),
            step_expr: "1".into(),
            sweep: Default::default(),
        },
        suppressed_pads: Default::default(),
    });

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_arrays(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 3);
    for (i, pad) in out.iter().enumerate() {
        assert!(approx_eq(pad.position[0], i as f64, 1e-9));
        assert!(approx_eq(pad.position[1], 0.0, 1e-9));
    }
    // Numbers: 1, 2, 3.
    assert_eq!(out[0].number, "1");
    assert_eq!(out[1].number, "2");
    assert_eq!(out[2].number, "3");
}

#[test]
fn a_numbered_grid_pad_size_follows_its_own_row_and_column() {
    // Numbering writes the shared eval context's array index; each pad
    // must still be sized at its own (i, j) (#1515 review).
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    s.attach_pad(p, smd_rect_pad("0", "1mm + i * 1mm", "1mm + j * 1mm"));
    s.data.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Grid {
            source: p,
            nx_expr: "2".into(),
            ny_expr: "2".into(),
            dx_expr: "5mm".into(),
            dy_expr: "5mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::LinearIncrement {
            start_expr: "1".into(),
            step_expr: "1".into(),
            sweep: Default::default(),
        },
        suppressed_pads: Default::default(),
    });

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_arrays(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 4, "{warnings:?}");
    for pad in &out {
        let i = (pad.position[0] / 5.0).round();
        let j = (pad.position[1] / 5.0).round();
        assert!(
            approx_eq(pad.size[0], 1.0 + i, 1e-9) && approx_eq(pad.size[1], 1.0 + j, 1e-9),
            "pad at ({i}, {j}) sized {:?}",
            pad.size
        );
    }
}

// ─────────────────────────────────────────────────────────────────────
// Test 10b — v0.23 per-instance suppression skips selected (i, j).
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_grid_array_with_suppressed_instances_skips_selected_cells() {
    use signex_sketch::array::GridDepopulation;

    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    s.attach_pad(p, smd_rect_pad("0", "1.0mm", "0.5mm"));

    // 3x3 grid (9 cells), suppress (0,0), (1,1), (2,2) → 6 pads remain.
    s.data.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Grid {
            source: p,
            nx_expr: "3".into(),
            ny_expr: "3".into(),
            dx_expr: "1mm".into(),
            dy_expr: "1mm".into(),
            depopulation: Some(GridDepopulation {
                mask_expr: String::new(),
                suppressed_instances: vec![(0, 0), (1, 1), (2, 2)],
            }),
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_arrays(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    // 9 - 3 = 6 pads.
    assert_eq!(out.len(), 6);
    // Diagonal positions must not appear.
    for pad in &out {
        let x = pad.position[0];
        let y = pad.position[1];
        let on_diagonal = (approx_eq(x, 0.0, 1e-9) && approx_eq(y, 0.0, 1e-9))
            || (approx_eq(x, 1.0, 1e-9) && approx_eq(y, 1.0, 1e-9))
            || (approx_eq(x, 2.0, 1e-9) && approx_eq(y, 2.0, 1e-9));
        assert!(!on_diagonal, "diagonal cell {x},{y} should be suppressed");
    }
}

#[test]
fn bake_polar_array_with_suppressed_instances_skips_selected_indices() {
    use signex_sketch::array::GridDepopulation;

    let mut s = Sketch::new();
    let centre = s.add_point(0.0, 0.0);
    let src = s.add_point(1.0, 0.0);
    s.attach_pad(src, smd_rect_pad("0", "0.5mm", "0.5mm"));

    // 4-instance polar, suppress index 2 → 3 pads remain.
    s.data.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Polar {
            source: src,
            center: centre,
            count_expr: "4".into(),
            sweep_angle_expr: "360deg".into(),
            depopulation: Some(GridDepopulation {
                mask_expr: String::new(),
                suppressed_instances: vec![(2, 0)],
            }),
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });

    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_arrays(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    assert_eq!(out.len(), 3);
}

// ─────────────────────────────────────────────────────────────────────
// Test 11 — Custom::SketchProfile native bake (v0.14.1).
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_a_plain_rect_sketch_profile_as_a_standard_rect() {
    use signex_sketch::attr::{CustomPadShape, PadShape};
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::Plane;

    let mut s = Sketch::new();
    let plane = s.plane;
    let pad_pt = s.add_point(5.0, 5.0);

    // Build a 1×1 mm rectangle (4 lines + 4 corner Points) located at
    // (5, 5) → (6, 6) in footprint mm.
    let p1 = SketchEntityId::new();
    let p2 = SketchEntityId::new();
    let p3 = SketchEntityId::new();
    let p4 = SketchEntityId::new();
    s.data
        .entities
        .push(Entity::new(p1, plane, EntityKind::Point { x: 5.0, y: 5.0 }));
    s.data
        .entities
        .push(Entity::new(p2, plane, EntityKind::Point { x: 6.0, y: 5.0 }));
    s.data
        .entities
        .push(Entity::new(p3, plane, EntityKind::Point { x: 6.0, y: 6.0 }));
    s.data
        .entities
        .push(Entity::new(p4, plane, EntityKind::Point { x: 5.0, y: 6.0 }));
    let l1 = SketchEntityId::new();
    let l2 = SketchEntityId::new();
    let l3 = SketchEntityId::new();
    let l4 = SketchEntityId::new();
    s.data.entities.push(Entity::new(
        l1,
        plane,
        EntityKind::Line { start: p1, end: p2 },
    ));
    s.data.entities.push(Entity::new(
        l2,
        plane,
        EntityKind::Line { start: p2, end: p3 },
    ));
    s.data.entities.push(Entity::new(
        l3,
        plane,
        EntityKind::Line { start: p3, end: p4 },
    ));
    s.data.entities.push(Entity::new(
        l4,
        plane,
        EntityKind::Line { start: p4, end: p1 },
    ));

    // Pad sits at the rectangle's lower-left corner (5, 5). Profile
    // baked relative to pad position: world (5,5)→(6,6) becomes
    // local (0,0)→(1,1).
    let mut pad = smd_rect_pad("1", "1.0mm", "1.0mm");
    pad.shape = PadShape::Custom(CustomPadShape::SketchProfile { source: vec![l1] });
    s.attach_pad(pad_pt, pad);
    // Need to suppress the pad-point's own contribution as a corner —
    // ensure pad_pt isn't picked up by the walker. Setting it as
    // construction would also drop it from the topology, so leave it
    // as a Point-kind entity (Points aren't edges so they don't enter
    // the adjacency).

    let _ = Plane {
        id: plane,
        kind: signex_sketch::plane::PlaneKind::BoardTop,
    };
    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");

    // Mockup row 219: a plain axis-aligned rectangle profile bakes as a
    // standard Rect pad at the profile's centre; only another outline bakes
    // custom (`pad_profile` tests).
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].shape, LibPadShape::Rect);
    assert!(approx_eq(out[0].size[0], 1.0, 1e-9) && approx_eq(out[0].size[1], 1.0, 1e-9));
    assert!(approx_eq(out[0].position[0], 5.5, 1e-9));
    assert!(approx_eq(out[0].position[1], 5.5, 1e-9));
    assert!(
        !warnings.iter().any(|w| matches!(
            w,
            BakeWarning::CustomProfileEmpty { .. } | BakeWarning::CustomProfileTraceFailed { .. }
        )),
        "v0.14.1 should not fall back; got {warnings:?}"
    );
}

// ─────────────────────────────────────────────────────────────────────
// Smoke: verify the LibPad structure round-trips through bake without
// dropping any layer info — guards against accidental dedup bugs.
// ─────────────────────────────────────────────────────────────────────

#[test]
fn bake_layers_use_altium_label_strings() {
    let mut s = Sketch::new();
    let p = s.add_point(0.0, 0.0);
    s.attach_pad(p, smd_rect_pad("1", "1.0mm", "0.5mm"));
    let solve = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");
    let pad = &out[0];
    // Sanity check: at least one layer must be a known altium-label string.
    let want = ["Top Layer", "Top Solder", "Top Paste"];
    for w in want {
        assert!(
            pad.layers.iter().any(|l: &LayerId| l.as_str() == w),
            "expected layer '{w}' in {:?}",
            pad.layers
        );
    }
}

// ─────────────────────────────────────────────────────────────────────
// Parameters keep their unit family: a ratio is a count, an angle an angle.
// ─────────────────────────────────────────────────────────────────────

/// Resolve the sketch's own parameter table the way the editor does.
fn resolved_params(data: &SketchData) -> HashMap<String, f64> {
    signex_sketch::parameter::resolve(&data.parameters).expect("parameters resolve")
}

#[test]
fn ratio_parameter_drives_a_round_rect_pad() {
    let mut s = Sketch::new();
    s.data.parameters.insert("corner_ratio", "0.25");
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "1mm", "1mm");
    pad.shape = PadShape::RoundRect {
        radius_ratio_expr: "= corner_ratio".into(),
    };
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let params = resolved_params(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &params, &mut out, &mut warnings).expect("ratio parameter bakes");

    assert_eq!(out.len(), 1);
    match &out[0].shape {
        LibPadShape::RoundRect { radius_ratio } => {
            assert!(approx_eq(*radius_ratio, 0.25, 1e-9), "{radius_ratio}")
        }
        other => panic!("expected RoundRect, got {other:?}"),
    }
}

#[test]
fn angle_parameter_drives_pad_rotation() {
    let mut s = Sketch::new();
    s.data.parameters.insert("tilt", "30deg");
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "1mm", "1mm");
    pad.rotation_expr = Some("= tilt".into());
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let params = resolved_params(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &params, &mut out, &mut warnings).expect("angle parameter bakes");

    assert_eq!(out.len(), 1);
    assert!(
        approx_eq(out[0].rotation, 30.0, 1e-9),
        "{}",
        out[0].rotation
    );
}

#[test]
fn unitless_parameter_is_a_length_where_a_length_is_expected() {
    let mut s = Sketch::new();
    s.data.parameters.insert("pad_w", "1.5");
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "= pad_w", "= pad_w + 1mm");
    pad.shape = PadShape::Rect;
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let params = resolved_params(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &params, &mut out, &mut warnings).expect("unitless param bakes");

    assert_eq!(out.len(), 1);
    assert!(approx_eq(out[0].size[0], 1.5, 1e-9), "{:?}", out[0].size);
    assert!(approx_eq(out[0].size[1], 2.5, 1e-9), "{:?}", out[0].size);
}

#[test]
fn unitless_parameter_stays_a_count_as_a_ratio() {
    let mut s = Sketch::new();
    s.data.parameters.insert("r", "0.25");
    let p = s.add_point(0.0, 0.0);
    let mut pad = smd_rect_pad("1", "r * 4mm", "1mm");
    pad.shape = PadShape::RoundRect {
        radius_ratio_expr: "= r".into(),
    };
    s.attach_pad(p, pad);

    let solve = solve(&s.data);
    let params = resolved_params(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solve, &params, &mut out, &mut warnings).expect("bakes");
    assert!(approx_eq(out[0].size[0], 1.0, 1e-9), "{:?}", out[0].size);
    assert!(matches!(
        out[0].shape,
        LibPadShape::RoundRect { radius_ratio } if approx_eq(radius_ratio, 0.25, 1e-9)
    ));
}

/// #2242: a trapezoid bakes its delta, and one too wide for the pad's size
/// (which a board refuses) is named in a warning.
#[test]
fn bake_trapezoid_warns_when_its_delta_makes_no_copper() {
    let bake = |delta_x: &str| {
        let mut s = Sketch::new();
        let p = s.add_point(0.0, 0.0);
        let mut pad = smd_rect_pad("1", "1.0mm", "0.5mm");
        pad.shape = PadShape::Trapezoid {
            delta_x_expr: delta_x.into(),
            delta_y_expr: "0mm".into(),
        };
        s.attach_pad(p, pad);
        let solve = solve(&s.data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_pads(&s.data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");
        (out, warnings)
    };
    let (out, warnings) = bake("0.5mm");
    match out[0].shape {
        LibPadShape::Trapezoid { delta } => assert!(approx_eq(delta[0], 0.5, 1e-9)),
        ref other => panic!("expected Trapezoid, got {other:?}"),
    }
    assert!(warnings.is_empty(), "{warnings:?}");

    let (_, warnings) = bake("2.5mm");
    assert!(
        warnings.contains(&BakeWarning::TrapezoidNoCopper {
            pad: "1".into(),
            fault: signex_types::pcb_pad_shape::PadShapeFault::DeltaTooWide,
        }),
        "{warnings:?}"
    );
}

// ─────────────────────────────────────────────────────────────────────
// #2687 — a suppressed constraint does not drive the bake.
// ─────────────────────────────────────────────────────────────────────

/// Pad 2 sits 5 mm right of a fixed pad 1, held level, by a driving
/// distance; a second distance asks for 7 mm. Suppressed, the 7 mm is
/// skipped and the pad bakes at 5 mm; switched on, the sketch does not
/// solve and nothing bakes.
#[test]
fn a_suppressed_dimension_does_not_move_the_baked_pad() {
    use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
    use signex_sketch::id::ConstraintId;

    let mut s = Sketch::new();
    let p1 = s.add_point(0.0, 0.0);
    let p2 = s.add_point(4.0, 0.3);
    s.attach_pad(p1, smd_rect_pad("1", "1.0mm", "0.5mm"));
    s.attach_pad(p2, smd_rect_pad("2", "1.0mm", "0.5mm"));
    let distance = |mm: f64| ConstraintKind::DistancePtPt {
        p1,
        p2,
        target: DimTarget::Literal(mm),
    };
    let clash = ConstraintId::new();
    let kinds = [
        (ConstraintId::new(), ConstraintKind::Fixed { point: p1 }),
        (ConstraintId::new(), distance(5.0)),
        (clash, distance(7.0)),
    ];
    s.data
        .constraints
        .extend(kinds.into_iter().map(|(id, kind)| Constraint {
            id,
            kind,
            suppressed: id == clash,
        }));
    let line = SketchEntityId::new();
    s.data.entities.push(Entity::new(
        line,
        s.plane,
        EntityKind::Line { start: p1, end: p2 },
    ));
    s.data.constraints.push(Constraint {
        id: ConstraintId::new(),
        kind: ConstraintKind::Horizontal { line },
        suppressed: false,
    });

    let solved = solve(&s.data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&s.data, &solved, &HashMap::new(), &mut out, &mut warnings).expect("bake ok");
    let pad2 = out.iter().find(|p| p.number == "2").expect("pad 2 bakes");
    assert!(
        approx_eq(pad2.position[0], 5.0, 1e-6),
        "{:?}",
        pad2.position
    );
    assert!(
        approx_eq(pad2.position[1], 0.0, 1e-6),
        "{:?}",
        pad2.position
    );

    assert!(s.data.set_suppressed(clash, false));
    assert!(
        Solver::default()
            .solve(&s.data, &ResolvedParams::new())
            .is_err(),
        "switched on, 5 mm and 7 mm clash and there is nothing to bake"
    );
}
