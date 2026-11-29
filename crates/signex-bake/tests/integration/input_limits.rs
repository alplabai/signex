//! #678 — the bake must refuse non-finite pad dimensions and cap array
//! instance counts instead of emitting NaN pads or hanging the editor.

use std::collections::HashMap;

use signex_bake::array::MAX_ARRAY_INSTANCES;
use signex_bake::{BakeWarning, bake_arrays, bake_pads};
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{PadAttr, PadKind, PadShape, PadSide, PasteAperturePattern};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::Solver;
use signex_sketch::solver::residual::ResolvedParams;

fn pad(w: &str, h: &str) -> PadAttr {
    PadAttr {
        number: "1".into(),
        kind: PadKind::Smd,
        side: PadSide::Top,
        shape: PadShape::Rect,
        size_x_expr: w.into(),
        size_y_expr: h.into(),
        paste_apertures: PasteAperturePattern::Single,
        ..PadAttr::default()
    }
}

/// A sketch with one pad-carrying point at the origin (plus the plane).
fn sketch_with_pad(w: &str, h: &str) -> (SketchData, SketchEntityId, PlaneId) {
    let plane = Plane {
        id: PlaneId::new(),
        kind: PlaneKind::BoardTop,
    };
    let plane_id = plane.id;
    let mut data = SketchData::default();
    data.planes.push(plane);
    let id = SketchEntityId::new();
    let mut entity = Entity::new(id, plane_id, EntityKind::Point { x: 0.0, y: 0.0 });
    entity.pad = Some(pad(w, h));
    data.entities.push(entity);
    (data, id, plane_id)
}

fn solved(data: &SketchData) -> signex_sketch::solver::FullSolveOutput {
    Solver::default()
        .solve(data, &ResolvedParams::new())
        .expect("fixture solves")
}

fn bake_array(kind: ArrayKind, data: &mut SketchData) -> (usize, Vec<BakeWarning>) {
    data.arrays.push(Array {
        id: ArrayId::new(),
        kind,
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    let solve = solved(data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_arrays(data, &solve, &HashMap::new(), &mut out, &mut warnings).expect("bake returns Ok");
    (out.len(), warnings)
}

fn assert_capped(baked: usize, warnings: &[BakeWarning]) {
    assert_eq!(baked, 0, "an over-cap array must bake nothing");
    assert!(
        warnings.iter().any(|w| matches!(
            w,
            BakeWarning::ArrayOverCap {
                limit: MAX_ARRAY_INSTANCES,
                ..
            } | BakeWarning::ArrayCountOverflows {
                limit: MAX_ARRAY_INSTANCES,
                ..
            }
        )),
        "the cap must be reported, got {warnings:?}"
    );
}

#[test]
fn pad_size_from_nan_expression_is_an_error_not_a_nan_pad() {
    let (data, _, _) = sketch_with_pad("2mm * (0-1)^0.5", "1mm");
    let solve = solved(&data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    let result = bake_pads(&data, &solve, &HashMap::new(), &mut out, &mut warnings);
    assert!(result.is_err(), "NaN pad size must not bake: {out:?}");
}

#[test]
fn grid_array_over_the_cap_is_skipped_with_a_warning() {
    let (mut data, src, _) = sketch_with_pad("1mm", "1mm");
    // 200 x 200 = 40_000 instances, past MAX_ARRAY_INSTANCES.
    let (baked, warnings) = bake_array(
        ArrayKind::Grid {
            source: src,
            nx_expr: "200".into(),
            ny_expr: "200".into(),
            dx_expr: "1mm".into(),
            dy_expr: "1mm".into(),
            depopulation: None,
        },
        &mut data,
    );
    const { assert!(200 * 200 > MAX_ARRAY_INSTANCES) };
    assert_capped(baked, &warnings);
}

#[test]
fn grid_array_with_a_product_that_overflows_is_skipped() {
    let (mut data, src, _) = sketch_with_pad("1mm", "1mm");
    let (baked, warnings) = bake_array(
        ArrayKind::Grid {
            source: src,
            nx_expr: "9000000000000000000".into(),
            ny_expr: "9000000000000000000".into(),
            dx_expr: "1mm".into(),
            dy_expr: "1mm".into(),
            depopulation: None,
        },
        &mut data,
    );
    assert_capped(baked, &warnings);
}

#[test]
fn linear_array_over_the_cap_is_skipped_with_a_warning() {
    let (mut data, src, _) = sketch_with_pad("1mm", "1mm");
    let (baked, warnings) = bake_array(
        ArrayKind::Linear {
            source: src,
            count_expr: "1000000".into(),
            dx_expr: "1mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        &mut data,
    );
    assert_capped(baked, &warnings);
}

#[test]
fn polar_array_over_the_cap_is_skipped_with_a_warning() {
    let (mut data, src, plane) = sketch_with_pad("1mm", "1mm");
    let centre = SketchEntityId::new();
    data.entities.push(Entity::new(
        centre,
        plane,
        EntityKind::Point { x: 5.0, y: 0.0 },
    ));
    let (baked, warnings) = bake_array(
        ArrayKind::Polar {
            source: src,
            center: centre,
            count_expr: "1000000".into(),
            sweep_angle_expr: "360deg".into(),
            depopulation: None,
        },
        &mut data,
    );
    assert_capped(baked, &warnings);
}

#[test]
fn array_count_typed_as_a_length_or_angle_is_skipped_with_a_warning() {
    for which in 0..3 {
        let (mut data, src, plane) = sketch_with_pad("1mm", "1mm");
        let centre = SketchEntityId::new();
        data.entities.push(Entity::new(
            centre,
            plane,
            EntityKind::Point { x: 5.0, y: 0.0 },
        ));
        let kind = match which {
            0 => ArrayKind::Linear {
                source: src,
                count_expr: "5mm".into(),
                dx_expr: "1mm".into(),
                dy_expr: "0mm".into(),
                depopulation: None,
            },
            1 => ArrayKind::Polar {
                source: src,
                center: centre,
                count_expr: "90deg".into(),
                sweep_angle_expr: "360deg".into(),
                depopulation: None,
            },
            _ => ArrayKind::Grid {
                source: src,
                nx_expr: "3".into(),
                ny_expr: "2mm".into(),
                dx_expr: "1mm".into(),
                dy_expr: "1mm".into(),
                depopulation: None,
            },
        };
        let (baked, warnings) = bake_array(kind, &mut data);
        assert_eq!(baked, 0, "case {which}: a unit-typed count bakes nothing");
        assert!(
            warnings
                .iter()
                .any(|w| matches!(w, BakeWarning::ArrayCountNotANumber { .. })),
            "case {which}: {warnings:?}"
        );
    }
}

#[test]
fn array_at_the_cap_still_bakes() {
    let (mut data, src, _) = sketch_with_pad("1mm", "1mm");
    let (baked, warnings) = bake_array(
        ArrayKind::Linear {
            source: src,
            count_expr: "8".into(),
            dx_expr: "1mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        &mut data,
    );
    assert_eq!(baked, 8, "warnings: {warnings:?}");
}

#[test]
fn an_array_source_pad_is_baked_once_with_the_arrays_numbering() {
    let (mut data, source, _) = sketch_with_pad("1mm", "1mm");
    data.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source,
            count_expr: "3".into(),
            dx_expr: "2mm".into(),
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
    let solve = solved(&data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    // The app bakes both into one Vec.
    bake_pads(&data, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();
    bake_arrays(&data, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();

    let placed: Vec<(String, f64)> = out
        .iter()
        .map(|p| (p.number.clone(), p.position[0]))
        .collect();
    assert_eq!(
        placed,
        vec![("1".into(), 0.0), ("2".into(), 2.0), ("3".into(), 4.0)],
        "{warnings:?}"
    );
}

#[test]
fn a_skipped_array_leaves_its_source_pad_baked() {
    let (mut data, source, _) = sketch_with_pad("1mm", "1mm");
    data.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source,
            count_expr: "0".into(),
            dx_expr: "2mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    let solve = solved(&data);
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    bake_pads(&data, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();
    bake_arrays(&data, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();

    assert_eq!(out.len(), 1, "the source pad must survive a skipped array");
    assert!(
        warnings.contains(&BakeWarning::LinearCountRefused { source, count: 0 }),
        "{warnings:?}"
    );
}
