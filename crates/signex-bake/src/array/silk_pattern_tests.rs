//! #3244, mockup row 191: a footprint pattern whose source is a silk circle,
//! line or arc writes that silk at every instance, as the source bakes
//! alone; a source that is neither a pad nor silk is still skipped.

use std::collections::HashMap;

use signex_library::primitive::footprint::{FpGraphic, FpGraphicKind};
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::SilkAttr;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::residual::ResolvedParams;
use signex_sketch::solver::{FullSolveOutput, Solver};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

use crate::warning::BakeWarning;
use crate::{bake_arrays, bake_pads, bake_silk};

/// A circle of radius 0.5 centred at (2, 0), on Top silk when `silk`, and
/// a point at the origin to turn it about.
struct Fixture {
    sketch: SketchData,
    circle: SketchEntityId,
    origin: SketchEntityId,
}

fn fixture(silk: bool) -> Fixture {
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let origin = SketchEntityId::new();
    let centre = SketchEntityId::new();
    sketch.entities.push(Entity::new(
        origin,
        plane,
        EntityKind::Point { x: 0.0, y: 0.0 },
    ));
    sketch.entities.push(Entity::new(
        centre,
        plane,
        EntityKind::Point { x: 2.0, y: 0.0 },
    ));
    let circle = SketchEntityId::new();
    let mut entity = Entity::new(
        circle,
        plane,
        EntityKind::Circle {
            center: centre,
            radius: 0.5,
        },
    );
    if silk {
        entity.silk = Some(SilkAttr {
            layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        });
    }
    sketch.entities.push(entity);
    Fixture {
        sketch,
        circle,
        origin,
    }
}

fn polar(source: SketchEntityId, center: SketchEntityId, count: u32) -> Array {
    Array {
        id: ArrayId::new(),
        kind: ArrayKind::Polar {
            source,
            center,
            count_expr: count.to_string(),
            sweep_angle_expr: "360deg".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    }
}

fn linear(source: SketchEntityId, count: u32, dx_mm: f64) -> Array {
    Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source,
            count_expr: count.to_string(),
            dx_expr: format!("{dx_mm}mm"),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    }
}

fn solve(sketch: &SketchData) -> FullSolveOutput {
    Solver::default()
        .solve(sketch, &ResolvedParams::new())
        .expect("the fixture solves")
}

/// The Top silk the sketch bakes, the pads' count and every warning.
fn bake(sketch: &SketchData) -> (Vec<FpGraphic>, usize, Vec<BakeWarning>) {
    let solved = solve(sketch);
    let (mut pads, mut warnings) = (Vec::new(), Vec::new());
    let (mut silk_f, mut silk_b) = (Vec::new(), Vec::new());
    bake_pads(sketch, &solved, &HashMap::new(), &mut pads, &mut warnings).expect("pads bake");
    bake_arrays(sketch, &solved, &HashMap::new(), &mut pads, &mut warnings).expect("arrays bake");
    bake_silk(sketch, &solved, &mut silk_f, &mut silk_b, &mut warnings).expect("silk bakes");
    assert!(silk_b.is_empty(), "{silk_b:?}");
    (silk_f, pads.len(), warnings)
}

/// The centres of the circles in `silk`, each marked with `entity`.
fn circle_centres(silk: &[FpGraphic], entity: SketchEntityId) -> Vec<(f64, f64)> {
    silk.iter()
        .map(|g| {
            assert_eq!(g.sketch_entity, Some(entity), "{g:?}");
            match g.kind {
                FpGraphicKind::Circle { center, radius } => {
                    assert!((radius - 0.5).abs() < 1e-9, "{g:?}");
                    (center[0], center[1])
                }
                ref other => panic!("not a circle: {other:?}"),
            }
        })
        .collect()
}

fn has_centre(centres: &[(f64, f64)], x: f64, y: f64) -> bool {
    centres
        .iter()
        .any(|&(cx, cy)| (cx - x).abs() < 1e-6 && (cy - y).abs() < 1e-6)
}

fn skipped(warnings: &[BakeWarning]) -> bool {
    warnings
        .iter()
        .any(|w| matches!(w, BakeWarning::SourceNotPadOrSilk { .. }))
}

/// Old: "the source is not a pad — array skipped" and one circle. New:
/// one silk circle per instance of the circular pattern, and no warning.
#[test]
fn a_circular_pattern_of_a_silk_circle_bakes_a_circle_per_instance() {
    let mut f = fixture(true);
    f.sketch.arrays.push(polar(f.circle, f.origin, 4));

    let (silk, pads, warnings) = bake(&f.sketch);

    let centres = circle_centres(&silk, f.circle);
    assert_eq!(centres.len(), 4, "{centres:?}");
    for (x, y) in [(2.0, 0.0), (0.0, 2.0), (-2.0, 0.0), (0.0, -2.0)] {
        assert!(
            has_centre(&centres, x, y),
            "no circle at ({x}, {y}): {centres:?}"
        );
    }
    assert_eq!(pads, 0, "a silk pattern writes no pads");
    assert!(!skipped(&warnings), "{warnings:?}");
}

/// A linear pattern of the same circle steps it along x.
#[test]
fn a_linear_pattern_of_a_silk_circle_bakes_a_circle_per_instance() {
    let mut f = fixture(true);
    f.sketch.arrays.push(linear(f.circle, 3, 1.5));

    let (silk, _, warnings) = bake(&f.sketch);

    let centres = circle_centres(&silk, f.circle);
    assert_eq!(centres.len(), 3, "{centres:?}");
    for x in [2.0, 3.5, 5.0] {
        assert!(
            has_centre(&centres, x, 0.0),
            "no circle at x = {x}: {centres:?}"
        );
    }
    assert!(!skipped(&warnings), "{warnings:?}");
}

/// Without a pattern the silk circle bakes once, as before.
#[test]
fn an_unpatterned_silk_circle_bakes_once() {
    let f = fixture(true);
    let (silk, _, warnings) = bake(&f.sketch);
    let centres = circle_centres(&silk, f.circle);
    assert_eq!(centres.len(), 1, "{centres:?}");
    assert!(has_centre(&centres, 2.0, 0.0), "{centres:?}");
    assert!(!skipped(&warnings), "{warnings:?}");
}

/// A circle that bakes nothing alone (no role) still skips its pattern,
/// with the narrowed warning.
#[test]
fn a_pattern_of_a_circle_with_no_role_is_skipped_with_a_warning() {
    let mut f = fixture(false);
    f.sketch.arrays.push(polar(f.circle, f.origin, 4));

    let (silk, pads, warnings) = bake(&f.sketch);

    assert!(silk.is_empty(), "{silk:?}");
    assert_eq!(pads, 0);
    assert!(skipped(&warnings), "{warnings:?}");
}
