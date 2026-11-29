//! Suppressed constraints in the solve (mockup row 188, #2687): no
//! residual, no Jacobian row, no DOF taken, never a conflict, and a
//! suppressed Fixed holds nothing.

use std::collections::HashMap;

use crate::SolveError;
use crate::constraint::{Constraint, ConstraintKind, DimTarget};
use crate::entity::{Entity, EntityKind};
use crate::id::{ConstraintId, SketchEntityId};
use crate::plane::{Plane, PlaneId, PlaneKind};
use crate::sketch::SketchData;
use crate::solver::Solver;
use crate::solver::dof::DofColor;
use crate::solver::jacobian::jacobian;
use crate::solver::residual::total_residual;
use crate::solver::state::{pack, point_xy};

struct Rig {
    sketch: SketchData,
    fixed: ConstraintId,
    p1: SketchEntityId,
    p2: SketchEntityId,
}

/// P1 fixed at the origin, P2 at (4, 0.3), the line P1-P2 horizontal.
fn rig() -> Rig {
    let plane = PlaneId::new();
    let (p1, p2, line) = (
        SketchEntityId::new(),
        SketchEntityId::new(),
        SketchEntityId::new(),
    );
    let fixed = ConstraintId::new();
    let sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![
            Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
            Entity::new(p2, plane, EntityKind::Point { x: 4.0, y: 0.3 }),
            Entity::new(line, plane, EntityKind::Line { start: p1, end: p2 }),
        ],
        constraints: vec![
            Constraint {
                id: fixed,
                kind: ConstraintKind::Fixed { point: p1 },
                suppressed: false,
            },
            Constraint {
                id: ConstraintId::new(),
                kind: ConstraintKind::Horizontal { line },
                suppressed: false,
            },
        ],
        ..SketchData::default()
    };
    Rig {
        sketch,
        fixed,
        p1,
        p2,
    }
}

impl Rig {
    fn distance(&mut self, mm: f64) -> ConstraintId {
        let id = ConstraintId::new();
        self.sketch.constraints.push(Constraint {
            id,
            kind: ConstraintKind::DistancePtPt {
                p1: self.p1,
                p2: self.p2,
                target: DimTarget::Literal(mm),
            },
            suppressed: false,
        });
        id
    }

    fn rows(&self) -> usize {
        let packed = pack(&self.sketch);
        total_residual(&self.sketch, &packed.vector, &packed.index, &HashMap::new())
            .expect("evaluates")
            .len()
    }
}

#[test]
fn a_suppressed_constraint_adds_no_residual_and_takes_no_dof() {
    let mut rig = rig();
    let rows_before = rig.rows();
    let distance = rig.distance(5.0);
    assert_eq!(rig.rows(), rows_before + 1, "a distance adds a row");
    assert!(rig.sketch.set_suppressed(distance, true));
    assert_eq!(rig.rows(), rows_before, "a suppressed one adds none");

    let out = Solver::default()
        .solve(&rig.sketch, &HashMap::new())
        .expect("solves");
    let packed = pack(&rig.sketch);
    let j = jacobian(&rig.sketch, &packed.vector, &packed.index, &HashMap::new()).expect("j");
    assert_eq!(j.len(), rows_before, "no Jacobian row either");
    assert_eq!(
        out.colours.get(&rig.p2),
        Some(&DofColor::Under),
        "only the horizontal holds P2; the suppressed distance takes no DOF"
    );
    assert!(out.over_constraints.is_empty());
    assert!(out.redundant_constraints.is_empty());
}

#[test]
fn suppressing_one_of_two_clashing_dimensions_makes_the_sketch_solve_to_the_other() {
    let mut rig = rig();
    rig.distance(5.0);
    let clash = rig.distance(7.0);
    let err = Solver::default()
        .solve(&rig.sketch, &HashMap::new())
        .expect_err("5 mm and 7 mm cannot both hold");
    assert!(
        matches!(&err, SolveError::OverConstrained(ids) if ids.contains(&clash)),
        "{err:?}"
    );

    assert!(rig.sketch.set_suppressed(clash, true));
    let out = Solver::default()
        .solve(&rig.sketch, &HashMap::new())
        .expect("the suppressed dimension no longer clashes");
    assert!(!out.over_constraints.contains(&clash));
    let (x, y) =
        point_xy(rig.p2, &out.result.state, &out.result.index, &rig.sketch).expect("P2 placed");
    assert!(
        (x.hypot(y) - 5.0).abs() < 1e-6,
        "P2 at the 5 mm, not 7: {x}, {y}"
    );

    assert!(rig.sketch.set_suppressed(clash, false));
    assert!(
        Solver::default()
            .solve(&rig.sketch, &HashMap::new())
            .is_err(),
        "switched on again, it clashes again"
    );
}

#[test]
fn a_suppressed_fixed_holds_nothing() {
    let mut rig = rig();
    assert!(pack(&rig.sketch).index.fixed.contains(&rig.p1));
    assert!(rig.sketch.set_suppressed(rig.fixed, true));
    let packed = pack(&rig.sketch);
    assert!(!packed.index.fixed.contains(&rig.p1), "P1 is free");
    let out = Solver::default()
        .solve(&rig.sketch, &HashMap::new())
        .expect("solves");
    assert_eq!(out.colours.get(&rig.p1), Some(&DofColor::Under));
}
