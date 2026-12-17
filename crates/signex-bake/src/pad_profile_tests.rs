//! Mockup row 219: what a profile pad bakes as, and when it bakes nothing.

use std::collections::HashMap;

use signex_library::primitive::footprint::PadShape as LibPadShape;
use signex_sketch::Solver;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::entity::Entity;
use signex_sketch::parameter::resolve;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::pcb_pad_shape::PadShapeFault;

use super::*;

struct Fixture {
    sketch: SketchData,
    plane: PlaneId,
}

impl Fixture {
    fn new() -> Self {
        let plane = PlaneId::new();
        let mut sketch = SketchData::default();
        sketch.planes.push(Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        });
        Self { sketch, plane }
    }

    fn add(&mut self, kind: EntityKind) -> SketchEntityId {
        let id = SketchEntityId::new();
        self.sketch.entities.push(Entity::new(id, self.plane, kind));
        id
    }

    fn point(&mut self, x: f64, y: f64) -> SketchEntityId {
        self.add(EntityKind::Point { x, y })
    }

    /// Lines joining `corners` end to end and back to the first.
    fn polygon(&mut self, corners: &[(f64, f64)]) -> Vec<SketchEntityId> {
        let points: Vec<SketchEntityId> = corners.iter().map(|&(x, y)| self.point(x, y)).collect();
        (0..points.len())
            .map(|i| {
                self.add(EntityKind::Line {
                    start: points[i],
                    end: points[(i + 1) % points.len()],
                })
            })
            .collect()
    }

    /// A pad whose copper is the profile through `seed`, at `at`.
    fn pad_of(&mut self, seed: SketchEntityId, at: (f64, f64)) -> SketchEntityId {
        let id = self.point(at.0, at.1);
        let attr = PadAttr {
            number: "1".into(),
            name: "GND".into(),
            shape: PadShape::Custom(CustomPadShape::SketchProfile { source: vec![seed] }),
            size_x_expr: "1mm".into(),
            size_y_expr: "1mm".into(),
            ..PadAttr::default()
        };
        let entity = self
            .sketch
            .entities
            .iter_mut()
            .find(|e| e.id == id)
            .expect("the point was just added");
        entity.pad = Some(attr);
        id
    }

    fn solve(&self) -> FullSolveOutput {
        let params = resolve(&self.sketch.parameters).expect("no parameters to resolve");
        Solver::default()
            .solve(&self.sketch, &params)
            .expect("a free sketch solves")
    }
}

const L_SHAPE: [(f64, f64); 6] = [
    (0.0, 0.0),
    (3.0, 0.0),
    (3.0, 1.0),
    (1.0, 1.0),
    (1.0, 3.0),
    (0.0, 3.0),
];

#[test]
fn a_plain_rectangle_bakes_as_a_rect_with_its_size_and_centre() {
    let mut f = Fixture::new();
    let edges = f.polygon(&[(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)]);
    let solve = f.solve();

    let standard = standard_profile(&f.sketch, &solve, edges[2]).expect("a rectangle");

    assert_eq!(standard.shape, BakesAs::Rect);
    assert_eq!(standard.size, [4.0, 2.0]);
    assert_eq!(standard.centre, [2.0, 1.0]);
    assert_eq!(bakes_as(&f.sketch, &solve, edges[0]), BakesAs::Rect);
}

#[test]
fn an_l_shape_and_a_turned_square_bake_as_custom() {
    let mut f = Fixture::new();
    let l = f.polygon(&L_SHAPE);
    let diamond = f.polygon(&[(10.0, 0.0), (11.0, 1.0), (10.0, 2.0), (9.0, 1.0)]);
    let solve = f.solve();

    assert_eq!(bakes_as(&f.sketch, &solve, l[0]), BakesAs::Custom);
    assert_eq!(bakes_as(&f.sketch, &solve, diamond[0]), BakesAs::Custom);
}

#[test]
fn a_slot_along_x_bakes_as_an_oval() {
    let mut f = Fixture::new();
    let (p0, p1) = (f.point(0.0, 0.0), f.point(9.0, 0.0));
    let (p2, p3) = (f.point(9.0, 3.0), f.point(0.0, 3.0));
    let (right, left) = (f.point(9.0, 1.5), f.point(0.0, 1.5));
    let bottom = f.add(EntityKind::Line { start: p0, end: p1 });
    f.add(EntityKind::Arc {
        center: right,
        start: p1,
        end: p2,
        sweep_ccw: true,
    });
    f.add(EntityKind::Line { start: p2, end: p3 });
    f.add(EntityKind::Arc {
        center: left,
        start: p3,
        end: p0,
        sweep_ccw: true,
    });
    let solve = f.solve();

    let standard = standard_profile(&f.sketch, &solve, bottom).expect("a slot");

    assert_eq!(standard.shape, BakesAs::Oval);
    assert!((standard.size[0] - 12.0).abs() < 1e-9 && (standard.size[1] - 3.0).abs() < 1e-9);
    assert!((standard.centre[0] - 4.5).abs() < 1e-9 && (standard.centre[1] - 1.5).abs() < 1e-9);
}

#[test]
fn a_rectangle_pad_bakes_a_standard_rect_at_the_profile_centre() {
    let mut f = Fixture::new();
    let edges = f.polygon(&[(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)]);
    f.pad_of(edges[0], (2.0, 1.0));
    let solve = f.solve();
    let (mut out, mut warnings) = (Vec::new(), Vec::new());

    crate::bake_pads(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();

    assert_eq!(out.len(), 1, "{warnings:?}");
    assert_eq!(out[0].shape, LibPadShape::Rect);
    assert_eq!(out[0].size, [4.0, 2.0]);
    assert_eq!(out[0].position, [2.0, 1.0]);
}

#[test]
fn an_l_shaped_pad_bakes_custom_relative_to_its_point() {
    let mut f = Fixture::new();
    let edges = f.polygon(&L_SHAPE);
    f.pad_of(edges[0], (0.5, 0.5));
    let solve = f.solve();
    let (mut out, mut warnings) = (Vec::new(), Vec::new());

    crate::bake_pads(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();

    assert_eq!(out.len(), 1, "{warnings:?}");
    let LibPadShape::Custom(outline) = &out[0].shape else {
        panic!("expected a custom pad, got {:?}", out[0].shape);
    };
    assert_eq!(outline.points.len(), 6);
    assert!(outline.points.contains(&[-0.5, -0.5]));
}

/// Mockup row 219: every instance of a profile pattern bakes the source's
/// outline, moved by the pattern, and is its own pad.
#[test]
fn each_instance_of_a_profile_pattern_bakes_its_own_outline() {
    let mut f = Fixture::new();
    let edges = f.polygon(&L_SHAPE);
    let source = f.pad_of(edges[0], (0.5, 0.5));
    f.sketch.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source,
            count_expr: "3".into(),
            dx_expr: "5mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    let solve = f.solve();
    let (mut out, mut warnings) = (Vec::new(), Vec::new());

    crate::bake_pads(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();
    crate::bake_arrays(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();

    assert_eq!(out.len(), 3, "{warnings:?}");
    for (i, pad) in out.iter().enumerate() {
        assert!(
            (pad.position[0] - (0.5 + 5.0 * i as f64)).abs() < 1e-9,
            "{i}"
        );
        assert_eq!(
            pad.shape, out[0].shape,
            "instance {i} has the source outline"
        );
    }
}

#[test]
fn an_open_profile_bakes_nothing_and_names_its_open_ends() {
    let mut f = Fixture::new();
    let edges = f.polygon(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)]);
    f.pad_of(edges[0], (2.5, 2.5));
    let last = edges[3];
    f.sketch.entities.retain(|e| e.id != last);
    let solve = f.solve();
    let (mut out, mut warnings) = (Vec::new(), Vec::new());

    crate::bake_pads(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();

    assert!(out.is_empty(), "nothing bakes");
    assert!(
        warnings.contains(&BakeWarning::CustomProfileOpen {
            pad: "1 GND".into()
        }),
        "the pad is named by its number and name: {warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| matches!(
            w,
            BakeWarning::ProfileOpen {
                attr: ProfileAttr::Pad,
                ..
            }
        )),
        "{warnings:?}"
    );
}

#[test]
fn a_profile_that_crosses_itself_bakes_nothing() {
    let mut f = Fixture::new();
    // Its fourth edge crosses its second at (2, 2), and it still has area.
    let edges = f.polygon(&[(0.0, 0.0), (4.0, 0.0), (1.0, 3.0), (3.0, 3.0)]);
    f.pad_of(edges[0], (2.0, 1.0));
    let solve = f.solve();
    let (mut out, mut warnings) = (Vec::new(), Vec::new());

    crate::bake_pads(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();

    assert!(out.is_empty(), "nothing bakes");
    assert_eq!(
        warnings,
        [BakeWarning::CustomProfileRefused {
            pad: "1 GND".into(),
            fault: PadShapeFault::OutlineCrossesItself,
        }]
    );
}

/// A pattern of `count` copies of an L-shaped profile pad.
fn l_shaped_pattern(count: usize) -> Fixture {
    let mut f = Fixture::new();
    let edges = f.polygon(&L_SHAPE);
    let source = f.pad_of(edges[0], (0.5, 0.5));
    f.sketch.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source,
            count_expr: count.to_string(),
            dx_expr: "5mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    f
}

/// The profile walks one pad bake of `f` takes, and the pads it bakes.
fn traces_to_bake(f: &Fixture) -> (usize, usize) {
    use crate::pass_counts::{Pass, take};
    let solve = f.solve();
    let (mut out, mut warnings) = (Vec::new(), Vec::new());
    take(Pass::ProfileTrace);
    crate::bake_pads(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();
    crate::bake_arrays(&f.sketch, &solve, &HashMap::new(), &mut out, &mut warnings).unwrap();
    (take(Pass::ProfileTrace), out.len())
}

/// #3763 sketch-bake-6: the instances of a profile pattern share their
/// source's outline, so it is traced once per bake, not once (or three
/// times) per instance.
#[test]
fn a_profile_pattern_traces_its_outline_once_whatever_its_count() {
    let (few, few_pads) = traces_to_bake(&l_shaped_pattern(2));
    let (many, many_pads) = traces_to_bake(&l_shaped_pattern(8));

    assert_eq!((few_pads, many_pads), (2, 8));
    assert_eq!(many, few, "the walks do not grow with the instances");
}
