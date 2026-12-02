//! Which pattern instance a right-click finds (mockup rows 221 and 126): a
//! suppressed slot answers Restore, a kept one Suppress, and the source's
//! own slot is no instance.

use signex_sketch::SketchData;
use signex_sketch::Solver;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::solver::FullSolveOutput;

use super::pattern_hit::{Reach, instance_at};

/// A 2 x 2 grid of holes of radius 0.5 with its source centred on (1, 2),
/// 10 mm across and 5 mm down; instance `(1, 0)` is suppressed.
fn grid() -> (SketchData, ArrayId) {
    let plane = PlaneId::new();
    let mut sketch = SketchData::default();
    sketch.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    let (centre, hole) = (SketchEntityId::new(), SketchEntityId::new());
    sketch.entities.push(Entity::new(
        centre,
        plane,
        EntityKind::Point { x: 1.0, y: 2.0 },
    ));
    sketch.entities.push(Entity::new(
        hole,
        plane,
        EntityKind::Circle {
            center: centre,
            radius: 0.5,
        },
    ));
    let mut array = Array {
        id: ArrayId::new(),
        kind: ArrayKind::Grid {
            source: hole,
            nx_expr: "2".into(),
            ny_expr: "2".into(),
            dx_expr: "10mm".into(),
            dy_expr: "5mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    };
    assert!(array.kind.set_instance_suppressed(1, 0, true));
    let id = array.id;
    sketch.arrays.push(array);
    (sketch, id)
}

fn solved(sketch: &SketchData) -> FullSolveOutput {
    let params = signex_sketch::parameter::resolve(&sketch.parameters).expect("resolves");
    Solver::default().solve(sketch, &params).expect("solves")
}

#[test]
fn a_click_on_a_suppressed_slot_finds_it_to_restore() {
    let (sketch, array_id) = grid();
    let solve = solved(&sketch);
    let found = instance_at(&sketch, &solve, (11.1, 2.1), Reach::Click(0.1)).expect("a slot");
    assert_eq!((found.array_id, found.i, found.j), (array_id, 1, 0));
    assert!(found.is_suppressed);
}

#[test]
fn a_click_on_a_kept_slot_finds_it_to_suppress() {
    let (sketch, array_id) = grid();
    let solve = solved(&sketch);
    let found = instance_at(&sketch, &solve, (1.0, 7.0), Reach::Click(0.1)).expect("a slot");
    assert_eq!((found.array_id, found.i, found.j), (array_id, 0, 1));
    assert!(!found.is_suppressed);
}

#[test]
fn the_source_and_the_bare_canvas_are_no_instance() {
    let (sketch, _) = grid();
    let solve = solved(&sketch);
    assert_eq!(
        instance_at(&sketch, &solve, (1.0, 2.0), Reach::Click(0.1)),
        None,
        "the source's own slot"
    );
    assert_eq!(
        instance_at(&sketch, &solve, (6.0, 4.5), Reach::Click(0.1)),
        None,
        "between the instances"
    );
}
