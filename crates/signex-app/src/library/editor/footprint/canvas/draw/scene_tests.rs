//! #3279: the override dot marks every pad whose instance holds an
//! override, whatever pattern places it: a plain array, a pattern of a
//! pattern, a mirror.

use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{PadAttr, PadKind, PadShape, PadSide};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::{PadAttrOverride, PatternMirror, SketchData};
use signex_sketch::solver::Solver;
use signex_sketch::solver::residual::ResolvedParams;

use super::scene::override_dot_places;

/// A pad source at (1, 0) in a 4-way polar ring about the origin, the ring
/// repeated twice 20 mm apart, and the ring mirrored about x = 5. Returns
/// the sketch and the ids of the ring, the repeat and the mirror.
fn sketch() -> (SketchData, ArrayId, ArrayId, ArrayId) {
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let point = |sketch: &mut SketchData, x, y| {
        let id = SketchEntityId::new();
        sketch
            .entities
            .push(Entity::new(id, plane, EntityKind::Point { x, y }));
        id
    };
    let source = point(&mut sketch, 1.0, 0.0);
    sketch.entities.last_mut().unwrap().pad = Some(PadAttr {
        number: "1".into(),
        kind: PadKind::Smd,
        side: PadSide::Top,
        shape: PadShape::Rect,
        size_x_expr: "0.5mm".into(),
        size_y_expr: "0.5mm".into(),
        ..PadAttr::default()
    });
    let centre = point(&mut sketch, 0.0, 0.0);
    let a = point(&mut sketch, 5.0, -1.0);
    let b = point(&mut sketch, 5.0, 1.0);
    let line = SketchEntityId::new();
    sketch.entities.push(Entity::new(
        line,
        plane,
        EntityKind::Line { start: a, end: b },
    ));
    let ring = ArrayId::new();
    sketch.arrays.push(Array {
        id: ring,
        kind: ArrayKind::Polar {
            source,
            center: centre,
            count_expr: "4".into(),
            sweep_angle_expr: "360deg".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    let repeat = ArrayId::new();
    sketch.arrays.push(Array {
        id: repeat,
        kind: ArrayKind::Linear {
            source,
            count_expr: "2".into(),
            dx_expr: "20mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    sketch.set_pattern_source(repeat, ring).unwrap();
    let mirror = ArrayId::new();
    sketch
        .add_pattern_mirror(PatternMirror {
            id: mirror,
            pattern: ring,
            line,
        })
        .unwrap();
    (sketch, ring, repeat, mirror)
}

fn net(name: &str) -> PadAttrOverride {
    PadAttrOverride {
        net: Some(name.into()),
        ..PadAttrOverride::default()
    }
}

fn places(sketch: &SketchData) -> Vec<(f64, f64)> {
    let solved = Solver::default()
        .solve(sketch, &ResolvedParams::new())
        .expect("the sketch solves");
    override_dot_places(sketch, &solved)
        .into_iter()
        .map(|(x, y)| ((x * 1e6).round() / 1e6, (y * 1e6).round() / 1e6))
        .collect()
}

#[test]
fn a_pattern_of_a_pattern_instance_with_an_override_carries_the_dot() {
    let (mut sketch, _, repeat, _) = sketch();
    // Slot 1 of the repeat, instance 1 of the ring: (0, 1) moved 20 mm.
    sketch.set_override(repeat, 1, 1, net("GND"));
    assert_eq!(places(&sketch), [(20.0, 1.0)]);
}

#[test]
fn a_mirrored_instance_with_an_override_carries_the_dot() {
    let (mut sketch, _, _, mirror) = sketch();
    // The image of the ring's instance 2, (-1, 0), about x = 5.
    sketch.set_override(mirror, 2, 0, net("VCC"));
    assert_eq!(places(&sketch), [(11.0, 0.0)]);
}

#[test]
fn every_kind_of_pattern_marks_its_overridden_pad() {
    let (mut sketch, ring, repeat, mirror) = sketch();
    sketch.set_override(ring, 2, 0, net("A"));
    sketch.set_override(repeat, 1, 0, net("B"));
    sketch.set_override(mirror, 0, 0, net("C"));
    // An override of an instance the ring no longer has places no dot.
    sketch.set_override(ring, 7, 0, net("D"));
    assert_eq!(places(&sketch), [(-1.0, 0.0), (21.0, 0.0), (9.0, 0.0)]);
}
