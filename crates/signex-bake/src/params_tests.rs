//! #3763 sketch-bake-11: a bake resolves the parameter table's unit
//! families once, not once per bake module.

use signex_library::primitive::footprint::{Body3D, Polygon};
use signex_sketch::Solver;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{MountingHoleAttr, PadAttr, PadKind, PadShape, PadSide};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::parameter::resolve;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;

use crate::pass_counts::{Pass, take};

fn add(sketch: &mut SketchData, plane: PlaneId, kind: EntityKind) -> SketchEntityId {
    let id = SketchEntityId::new();
    sketch.entities.push(Entity::new(id, plane, kind));
    id
}

/// The four edges of the square with corners `(x0, y0)`, `(x1, y1)`.
fn square(sketch: &mut SketchData, plane: PlaneId, (x0, y0): (f64, f64), (x1, y1): (f64, f64)) {
    let corners: Vec<SketchEntityId> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        .into_iter()
        .map(|(x, y)| add(sketch, plane, EntityKind::Point { x, y }))
        .collect();
    for i in 0..4 {
        add(
            sketch,
            plane,
            EntityKind::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            },
        );
    }
}

/// A footprint sketch whose pad reads a length and an angle parameter,
/// repeated by an array, beside a body profile on a BodyTop plane.
fn footprint_sketch() -> SketchData {
    let (board, body) = (PlaneId::new(), PlaneId::new());
    let mut sketch = SketchData::default();
    sketch.planes.push(Plane {
        id: board,
        kind: PlaneKind::BoardTop,
    });
    sketch.planes.push(Plane {
        id: body,
        kind: PlaneKind::BodyTop {
            offset_z_expr: "= pad_w".into(),
        },
    });
    sketch.parameters.insert("pad_w", "0.5mm");
    sketch.parameters.insert("tilt", "30deg");
    let pad = add(&mut sketch, board, EntityKind::Point { x: 0.0, y: 0.0 });
    sketch.entities.last_mut().expect("the pad point").pad = Some(PadAttr {
        number: "1".into(),
        kind: PadKind::Smd,
        side: PadSide::Top,
        shape: PadShape::Rect,
        size_x_expr: "= pad_w".into(),
        size_y_expr: "= pad_w".into(),
        rotation_expr: Some("= tilt".into()),
        ..PadAttr::default()
    });
    sketch.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source: pad,
            count_expr: "3".into(),
            dx_expr: "= pad_w * 2".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    square(&mut sketch, body, (-1.0, -1.0), (4.0, 1.0));
    sketch
}

#[test]
fn a_footprint_bake_reads_the_units_its_solve_recorded() {
    let sketch = footprint_sketch();
    let params = resolve(&sketch.parameters).expect("the table resolves");
    let solve = Solver::default()
        .solve(&sketch, &params)
        .expect("the sketch solves");
    take(Pass::ParameterFamilies);

    let (mut pads, mut w) = (Vec::new(), Vec::new());
    crate::bake_pads_and_arrays(&sketch, &solve, &params, &mut pads, &mut w).unwrap();
    crate::bake_silk(&sketch, &solve, &mut Vec::new(), &mut Vec::new(), &mut w).unwrap();
    crate::bake_courtyard(&sketch, &solve, &mut Polygon::default(), &mut w).unwrap();
    crate::bake_pours(&sketch, &solve, &params, &mut Vec::new(), &mut w).unwrap();
    crate::bake_cutouts(&sketch, &solve, &params, &mut Vec::new(), &mut w).unwrap();
    crate::bake_v_scores(&sketch, &solve, &params, &mut Vec::new(), &mut w).unwrap();
    let mut body = Body3D::default();
    let body_baked = crate::bake_body3d(&sketch, &solve, &params, &mut body, &mut w).unwrap();

    assert_eq!(
        take(Pass::ParameterFamilies),
        0,
        "no module resolves the table"
    );
    // The units still reach the expressions: a length, an angle, a step.
    assert_eq!(pads.len(), 3, "{w:?}");
    assert!(pads.iter().all(|pad| (pad.rotation - 30.0).abs() < 1e-9));
    assert!((pads[2].position[0] - 2.0).abs() < 1e-9, "{:?}", pads[2]);
    assert!(body_baked);
    assert!((body.offset_z_mm - 0.5).abs() < 1e-6);
}

#[test]
fn a_board_bake_resolves_the_units_once() {
    let plane = PlaneId::new();
    let mut sketch = SketchData::default();
    sketch.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    sketch.parameters.insert("pitch", "10mm");
    square(&mut sketch, plane, (0.0, 0.0), (50.0, 30.0));
    for entity in &mut sketch.entities {
        entity.board_outline = matches!(entity.kind, EntityKind::Line { .. });
    }
    let center = add(&mut sketch, plane, EntityKind::Point { x: 5.0, y: 5.0 });
    let hole = add(
        &mut sketch,
        plane,
        EntityKind::Circle {
            center,
            radius: 1.5,
        },
    );
    sketch.entities.last_mut().expect("the hole").mounting_hole = Some(MountingHoleAttr::default());
    sketch.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source: hole,
            count_expr: "3".into(),
            dx_expr: "pitch".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    take(Pass::ParameterFamilies);

    let baked = crate::bake_board(&sketch, &[]).expect("the board bakes");

    assert_eq!(take(Pass::ParameterFamilies), 1);
    assert_eq!(baked.holes.len(), 3);
}

/// The families a solve records are the ones its table resolves to, so a
/// bake that reads them reads what resolving the table again would give.
#[test]
fn the_table_units_are_the_solves() {
    let sketch = footprint_sketch();
    let params = resolve(&sketch.parameters).expect("the table resolves");
    let solve = Solver::default()
        .solve(&sketch, &params)
        .expect("the sketch solves");

    assert_eq!(super::table_units(&sketch), solve.param_units);
}
