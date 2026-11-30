//! #3279: where the pad of an override key bakes, for a plain array, a
//! pattern of a pattern and a mirror, and the round trip through
//! `instance_at`.

use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::{PadAttr, PadKind, PadShape, PadSide};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::{PatternMirror, SketchData};
use signex_sketch::solver::residual::ResolvedParams;
use signex_sketch::solver::{FullSolveOutput, Solver};

use super::{instance_at, instance_position};

/// A pad source at (1, 0), a 4-way polar array of it about the origin, a
/// 2-slot linear array of that polar array 20 mm apart, and a mirror of
/// the polar array about the vertical line x = 5.
struct Fixture {
    sketch: SketchData,
    source: SketchEntityId,
    polar: ArrayId,
    outer: ArrayId,
    mirror: ArrayId,
}

fn fixture() -> Fixture {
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
    let polar = ArrayId::new();
    sketch.arrays.push(Array {
        id: polar,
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
    let outer = ArrayId::new();
    sketch.arrays.push(Array {
        id: outer,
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
    sketch.set_pattern_source(outer, polar).unwrap();
    let mirror = ArrayId::new();
    sketch
        .add_pattern_mirror(PatternMirror {
            id: mirror,
            pattern: polar,
            line,
        })
        .unwrap();
    Fixture {
        sketch,
        source,
        polar,
        outer,
        mirror,
    }
}

fn solve(sketch: &SketchData) -> FullSolveOutput {
    Solver::default()
        .solve(sketch, &ResolvedParams::new())
        .expect("the fixture solves")
}

fn assert_near(got: Option<(f64, f64)>, want: (f64, f64)) {
    let (x, y) = got.unwrap_or_else(|| panic!("no place, want {want:?}"));
    assert!(
        (x - want.0).abs() < 1e-9 && (y - want.1).abs() < 1e-9,
        "({x}, {y}), want {want:?}"
    );
}

#[test]
fn instance_position_places_a_plain_array_instance() {
    let f = fixture();
    let solved = solve(&f.sketch);
    let at = |i| instance_position(&f.sketch, &solved, (f.polar, i, 0));
    assert_near(at(0), (1.0, 0.0));
    assert_near(at(1), (0.0, 1.0));
    assert_near(at(2), (-1.0, 0.0));
    assert_eq!(at(4), None, "the ring has four instances");
}

#[test]
fn instance_position_places_a_plain_grid_instance_by_column_and_row() {
    let mut f = fixture();
    let grid = ArrayId::new();
    // The grid alone: the ring, its pattern and its mirror go.
    f.sketch.pattern_sources.clear();
    f.sketch.pattern_mirrors.clear();
    f.sketch.arrays = vec![Array {
        id: grid,
        kind: ArrayKind::Grid {
            source: f.source,
            nx_expr: "3".into(),
            ny_expr: "2".into(),
            dx_expr: "1mm".into(),
            dy_expr: "2mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    }];
    let solved = solve(&f.sketch);
    let at = |i, j| instance_position(&f.sketch, &solved, (grid, i, j));
    assert_near(at(2, 1), (3.0, 2.0));
    assert_eq!(
        instance_at(&f.sketch, &solved, (3.0, 2.0)),
        Some((grid, 2, 1))
    );
}

#[test]
fn instance_position_places_an_instance_of_a_pattern_of_a_pattern() {
    let f = fixture();
    let solved = solve(&f.sketch);
    let at = |slot, k| instance_position(&f.sketch, &solved, (f.outer, slot, k));
    assert_near(at(1, 0), (21.0, 0.0));
    assert_near(at(1, 1), (20.0, 1.0));
    assert_eq!(
        at(0, 1),
        None,
        "outer slot 0 is the polar array's own instances, under its keys"
    );
}

#[test]
fn instance_position_places_a_mirrored_instance() {
    let f = fixture();
    let solved = solve(&f.sketch);
    let at = |k| instance_position(&f.sketch, &solved, (f.mirror, k, 0));
    assert_near(at(0), (9.0, 0.0));
    assert_near(at(2), (11.0, 0.0));
    assert_eq!(at(4), None, "the mirror has four instances");
}

#[test]
fn instance_position_is_none_for_a_pattern_the_sketch_lacks() {
    let f = fixture();
    let solved = solve(&f.sketch);
    assert_eq!(
        instance_position(&f.sketch, &solved, (ArrayId::new(), 0, 0)),
        None
    );
}

/// Review of #3316: the override dots of many overrides come from one walk
/// of each pattern, in the bake's order; a key no pad bakes under has none.
#[test]
fn instance_positions_places_every_key_in_one_walk() {
    let f = fixture();
    let solved = solve(&f.sketch);
    let keys = [
        (f.polar, 2, 0),
        (f.polar, 1, 0),
        (f.polar, 9, 0),
        (f.mirror, 2, 0),
    ];
    let places = super::instance_positions(&f.sketch, &solved, &keys);
    assert_eq!(places.len(), 3, "{places:?}");
    assert_near(places.first().copied(), (0.0, 1.0));
    assert_near(places.get(1).copied(), (-1.0, 0.0));
    assert_near(places.get(2).copied(), (11.0, 0.0));
}

/// Review of #3316: a pad whose copper is a rectangle profile bakes at the
/// profile's centre shifted by the instance's offset, not at its point, and
/// `instance_position` and `instance_at` place it there too.
#[test]
fn a_rectangle_profile_pad_is_placed_at_its_profile_centre() {
    use std::collections::HashMap;

    use signex_sketch::attr::CustomPadShape;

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
    let corners = [(2.0, 1.0), (4.0, 1.0), (4.0, 3.0), (2.0, 3.0)];
    let ids: Vec<SketchEntityId> = corners
        .iter()
        .map(|&(x, y)| point(&mut sketch, x, y))
        .collect();
    let mut edges = Vec::new();
    for k in 0..ids.len() {
        let id = SketchEntityId::new();
        sketch.entities.push(Entity::new(
            id,
            plane,
            EntityKind::Line {
                start: ids[k],
                end: ids[(k + 1) % ids.len()],
            },
        ));
        edges.push(id);
    }
    let source = point(&mut sketch, 0.0, 0.0);
    sketch.entities.last_mut().unwrap().pad = Some(PadAttr {
        number: "1".into(),
        kind: PadKind::Smd,
        side: PadSide::Top,
        shape: PadShape::Custom(CustomPadShape::SketchProfile {
            source: vec![edges[0]],
        }),
        size_x_expr: "1mm".into(),
        size_y_expr: "1mm".into(),
        ..PadAttr::default()
    });
    let line = ArrayId::new();
    sketch.arrays.push(Array {
        id: line,
        kind: ArrayKind::Linear {
            source,
            count_expr: "3".into(),
            dx_expr: "10mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    let solved = solve(&sketch);
    let place = instance_position(&sketch, &solved, (line, 1, 0));
    assert_near(place, (13.0, 2.0));
    assert_eq!(
        instance_at(&sketch, &solved, (13.0, 2.0)),
        Some((line, 1, 0))
    );
    let mut baked = Vec::new();
    let mut warnings = Vec::new();
    crate::array::bake_arrays(&sketch, &solved, &HashMap::new(), &mut baked, &mut warnings)
        .expect("bake ok");
    assert!(
        baked
            .iter()
            .any(|p| (p.position[0] - 13.0).abs() < 1e-9 && (p.position[1] - 2.0).abs() < 1e-9),
        "the bake places it there too: {baked:?} {warnings:?}"
    );
}

#[test]
fn instance_at_of_instance_position_gives_back_every_key() {
    let f = fixture();
    let solved = solve(&f.sketch);
    let keys = (0..4).flat_map(|k| [(f.polar, k, 0), (f.outer, 1, k), (f.mirror, k, 0)]);
    for key in keys {
        let place = instance_position(&f.sketch, &solved, key)
            .unwrap_or_else(|| panic!("{key:?} places no pad"));
        assert_eq!(
            instance_at(&f.sketch, &solved, place),
            Some(key),
            "{place:?}"
        );
    }
}
