//! #3763 sketch-bake-5: the pad bake and the array bake together bake each
//! array once, and bake what the two passes bake one after the other.

use std::collections::HashMap;

use signex_library::primitive::footprint::Pad as LibPad;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{PadAttr, PadKind, PadShape, PadSide};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::residual::ResolvedParams;
use signex_sketch::solver::{FullSolveOutput, Solver};

use crate::pass_counts::{Pass, take};
use crate::warning::BakeWarning;
use crate::{bake_arrays, bake_pads, bake_pads_and_arrays};

/// A sketch of `pads` square pads along x, numbered from 1.
fn pads(pads: usize) -> (SketchData, Vec<SketchEntityId>) {
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let ids = (0..pads)
        .map(|i| {
            let id = SketchEntityId::new();
            let mut pad = Entity::new(
                id,
                plane,
                EntityKind::Point {
                    x: 10.0 * i as f64,
                    y: 0.0,
                },
            );
            pad.pad = Some(PadAttr {
                number: (i + 1).to_string(),
                kind: PadKind::Smd,
                side: PadSide::Top,
                shape: PadShape::Rect,
                size_x_expr: "0.5mm".into(),
                size_y_expr: "0.5mm".into(),
                ..PadAttr::default()
            });
            sketch.entities.push(pad);
            id
        })
        .collect();
    (sketch, ids)
}

/// A linear array of `count` copies of `source`, stepping up in y.
fn linear(source: SketchEntityId, count: &str) -> Array {
    Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source,
            count_expr: count.into(),
            dx_expr: "0mm".into(),
            dy_expr: "1mm".into(),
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

/// Two arrays, one skipped for a zero count, and a lone pad.
fn two_arrays_and_a_lone_pad() -> SketchData {
    let (mut sketch, ids) = pads(3);
    sketch.arrays.push(linear(ids[0], "3"));
    sketch.arrays.push(linear(ids[1], "0"));
    sketch
}

type Baked = (Vec<LibPad>, Vec<BakeWarning>);

fn one_after_the_other(sketch: &SketchData, solve: &FullSolveOutput) -> Baked {
    let (mut out, mut warnings) = (Vec::new(), Vec::new());
    bake_pads(sketch, solve, &HashMap::new(), &mut out, &mut warnings).expect("pads bake");
    bake_arrays(sketch, solve, &HashMap::new(), &mut out, &mut warnings).expect("arrays bake");
    (out, warnings)
}

fn together(sketch: &SketchData, solve: &FullSolveOutput) -> Baked {
    let (mut out, mut warnings) = (Vec::new(), Vec::new());
    bake_pads_and_arrays(sketch, solve, &HashMap::new(), &mut out, &mut warnings)
        .expect("pads and arrays bake");
    (out, warnings)
}

#[test]
fn the_pads_and_arrays_bake_each_array_once() {
    let sketch = two_arrays_and_a_lone_pad();
    let solve = solve(&sketch);
    take(Pass::PatternBake);

    together(&sketch, &solve);

    assert_eq!(take(Pass::PatternBake), sketch.arrays.len());
}

#[test]
fn baking_the_pads_and_arrays_together_bakes_what_they_bake_in_turn() {
    let sketch = two_arrays_and_a_lone_pad();
    let solve = solve(&sketch);

    let (out, warnings) = together(&sketch, &solve);

    assert_eq!(
        (out.clone(), warnings.clone()),
        one_after_the_other(&sketch, &solve)
    );
    let numbers: Vec<&str> = out.iter().map(|pad| pad.number.as_str()).collect();
    // The skipped array's source and the lone pad bake on their own, first;
    // the first array's three instances follow, its source among them.
    assert_eq!(numbers.len(), 5, "{numbers:?} {warnings:?}");
    assert_eq!(&numbers[..2], ["2", "3"]);
}
