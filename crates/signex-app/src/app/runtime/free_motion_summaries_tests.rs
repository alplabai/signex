//! #3242 (Caner 2026-11-28): a free-motion row names the closed shape it
//! moves, else the line that turns or one entity by kind and creation
//! order, and a turn names its pivot.

use signex_library::primitive::footprint::Footprint;
use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::free_motion::MotionKind;

use super::build_free_motion_summaries;
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit;
use crate::library::editor::footprint::sketch_mode::SketchEdit;
use crate::library::editor::footprint::state::FootprintEditorState;
use crate::panels::{EntityNameKind, EntityOrdinal, FreeMotionSummary, MotionObject};

/// A sketch on one plane: `points` at their coordinates, `lines` between
/// them by index, and `constraints` built from the point and line ids.
struct Drawing {
    data: SketchData,
    points: Vec<SketchEntityId>,
    lines: Vec<SketchEntityId>,
}

fn drawing(points: &[(f64, f64)], lines: &[(usize, usize)]) -> Drawing {
    let plane = PlaneId::new();
    let mut data = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let points: Vec<SketchEntityId> = points
        .iter()
        .map(|&(x, y)| {
            let id = SketchEntityId::new();
            data.entities
                .push(Entity::new(id, plane, EntityKind::Point { x, y }));
            id
        })
        .collect();
    let lines = lines
        .iter()
        .map(|&(a, b)| {
            let id = SketchEntityId::new();
            let kind = EntityKind::Line {
                start: points[a],
                end: points[b],
            };
            data.entities.push(Entity::new(id, plane, kind));
            id
        })
        .collect();
    Drawing {
        data,
        points,
        lines,
    }
}

fn constrain(d: &mut Drawing, kind: ConstraintKind) {
    d.data.constraints.push(Constraint {
        id: ConstraintId::new(),
        kind,
        suppressed: false,
    });
}

/// The rows the DOF card lists for `d` once solved.
fn rows(d: &Drawing) -> Vec<FreeMotionSummary> {
    let mut fp = Footprint::empty("motions");
    fp.sketch = Some(d.data.clone());
    let mut state = FootprintEditorState::from_footprint(&fp);
    let mut content = crate::app::FootprintContent::from_footprint(&fp);
    apply_sketch_edit(&mut state, &mut content, &mut fp, SketchEdit::ForceRebuild)
        .expect("solvable");
    let solve = content.last_solve.as_ref().expect("a solve");
    build_free_motion_summaries(&solve.free_motions, fp.sketch.as_ref())
}

fn entity(kind: EntityNameKind, ordinal: usize) -> MotionObject {
    MotionObject::Entity(EntityOrdinal { kind, ordinal })
}

#[test]
fn a_pinned_line_is_named_as_the_line_turning_about_its_start() {
    let mut d = drawing(&[(0.0, 0.0), (5.0, 0.0)], &[(0, 1)]);
    let (start, end) = (d.points[0], d.points[1]);
    constrain(&mut d, ConstraintKind::Fixed { point: start });
    constrain(
        &mut d,
        ConstraintKind::DistancePtPt {
            p1: start,
            p2: end,
            target: DimTarget::Literal(5.0),
        },
    );
    let [row] = rows(&d).try_into().expect("one motion");
    assert_eq!(row.object, entity(EntityNameKind::Line, 1));
    assert_eq!(row.kind, MotionKind::Rotate { about: start });
    assert_eq!(row.pivot, Some(entity(EntityNameKind::Point, 1)));
    assert_eq!(row.focus_entity_id, end, "Show selects what moves");
}

#[test]
fn a_loose_point_is_named_by_its_kind_and_creation_order() {
    let mut d = drawing(&[(0.0, 0.0), (5.0, 0.0), (9.0, 9.0)], &[(0, 1)]);
    let (start, end) = (d.points[0], d.points[1]);
    constrain(&mut d, ConstraintKind::Fixed { point: start });
    constrain(&mut d, ConstraintKind::Fixed { point: end });
    let rows = rows(&d);
    let objects: Vec<MotionObject> = rows.iter().map(|r| r.object).collect();
    let third = entity(EntityNameKind::Point, 3);
    assert_eq!(objects, [third, third], "{rows:?}");
    let kinds: Vec<MotionKind> = rows.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [MotionKind::SlideX, MotionKind::SlideY]);
}

#[test]
fn a_closed_shape_that_slides_is_named_by_its_profile() {
    // A 4 × 2 rectangle held square and sized, but not placed.
    let mut d = drawing(
        &[(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)],
        &[(0, 1), (1, 2), (2, 3), (3, 0)],
    );
    let [bottom, right, top, left] = [d.lines[0], d.lines[1], d.lines[2], d.lines[3]];
    for line in [bottom, top] {
        constrain(&mut d, ConstraintKind::Horizontal { line });
    }
    for line in [right, left] {
        constrain(&mut d, ConstraintKind::Vertical { line });
    }
    let (p0, p1, p3) = (d.points[0], d.points[1], d.points[3]);
    for (p2, mm) in [(p1, 4.0), (p3, 2.0)] {
        constrain(
            &mut d,
            ConstraintKind::DistancePtPt {
                p1: p0,
                p2,
                target: DimTarget::Literal(mm),
            },
        );
    }
    let seed = signex_bake::closed_profiles::closed_profiles(&d.data)
        .first()
        .expect("the rectangle is a closed profile")
        .seed;
    let rows = rows(&d);
    assert_eq!(rows.len(), 2, "{rows:?}");
    for row in &rows {
        let MotionObject::Profile { seed: named, .. } = row.object else {
            panic!("named by its profile: {row:?}");
        };
        assert_eq!(named, seed);
    }
}
