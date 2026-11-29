//! Suppressed constraints (mockup row 188, #2687): a constraint switched
//! off for now, to see what the sketch does without it. It stays in the
//! sketch and in the file, but the solver and the bake skip it
//! ([`SketchData::driving_constraints`]).
//!
//! The flag is [`Constraint::suppressed`], stored on the constraint as
//! `suppressed = true` and written only while set. A footprint file with a
//! suppressed constraint writes `snxfpt/1.8`. Footprint sketch only: a
//! board sketch does not store it yet, so the board file strips it
//! ([`SketchData::clear_suppressed`]).
//!
//! [`Constraint::suppressed`]: crate::sketch::constraint::Constraint::suppressed

use crate::sketch::data::SketchData;
use crate::sketch::id::ConstraintId;

impl SketchData {
    /// Whether constraint `id` is suppressed.
    pub fn is_suppressed(&self, id: ConstraintId) -> bool {
        self.constraints.iter().any(|c| c.id == id && c.suppressed)
    }

    /// Suppress constraint `id`, or switch it on again. Returns whether the
    /// sketch changed: an unknown id, or the state it already has, changes
    /// nothing.
    pub fn set_suppressed(&mut self, id: ConstraintId, suppressed: bool) -> bool {
        match self.constraints.iter_mut().find(|c| c.id == id) {
            Some(c) if c.suppressed != suppressed => {
                c.suppressed = suppressed;
                true
            }
            _ => false,
        }
    }

    /// Whether any constraint is suppressed: the `snxfpt/1.8` trigger.
    pub fn has_suppressed_constraint(&self) -> bool {
        self.constraints.iter().any(|c| c.suppressed)
    }

    /// Switch every suppressed constraint on again. Returns how many were
    /// suppressed. The board file calls it: a board sketch does not store
    /// the flag yet.
    pub fn clear_suppressed(&mut self) -> usize {
        let mut cleared = 0;
        for c in self.constraints.iter_mut().filter(|c| c.suppressed) {
            c.suppressed = false;
            cleared += 1;
        }
        cleared
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::constraint::{Constraint, ConstraintKind, DimTarget};
    use crate::sketch::id::SketchEntityId;

    /// A distance and a horizontal, with their ids.
    fn sketch() -> (SketchData, ConstraintId, ConstraintId) {
        let (dim, relation) = (ConstraintId::new(), ConstraintId::new());
        let sketch = SketchData {
            constraints: vec![
                Constraint {
                    id: dim,
                    kind: ConstraintKind::DistancePtPt {
                        p1: SketchEntityId::new(),
                        p2: SketchEntityId::new(),
                        target: DimTarget::Literal(2.0),
                    },
                    suppressed: false,
                },
                Constraint {
                    id: relation,
                    kind: ConstraintKind::Horizontal {
                        line: SketchEntityId::new(),
                    },
                    suppressed: false,
                },
            ],
            ..SketchData::default()
        };
        (sketch, dim, relation)
    }

    #[test]
    fn any_constraint_can_be_suppressed_and_switched_on_again() {
        let (mut sketch, dim, relation) = sketch();
        assert!(!sketch.has_suppressed_constraint());
        assert!(sketch.set_suppressed(relation, true), "a relation");
        assert!(sketch.set_suppressed(dim, true), "a dimension");
        assert!(sketch.is_suppressed(relation) && sketch.is_suppressed(dim));
        assert!(!sketch.set_suppressed(dim, true), "already suppressed");
        assert!(
            !sketch.set_suppressed(ConstraintId::new(), true),
            "an unknown id changes nothing"
        );
        assert!(sketch.has_suppressed_constraint());

        assert!(sketch.set_suppressed(dim, false));
        assert!(!sketch.is_suppressed(dim));
        assert!(!sketch.set_suppressed(dim, false), "already on");
        assert_eq!(sketch.clear_suppressed(), 1);
        assert!(!sketch.has_suppressed_constraint());
    }

    #[test]
    fn a_suppressed_constraint_leaves_the_driving_list() {
        let (mut sketch, dim, relation) = sketch();
        sketch.set_suppressed(relation, true);
        let driving: Vec<ConstraintId> = sketch.driving_constraints().map(|c| c.id).collect();
        assert_eq!(driving, [dim]);
        // Suppressed and driven at once: still out of the solve, and making
        // it driving again does not switch it on.
        assert!(sketch.set_driven(dim, true));
        sketch.set_suppressed(dim, true);
        assert!(sketch.set_driven(dim, false));
        assert_eq!(sketch.driving_constraints().count(), 0);
    }

    #[test]
    fn the_flag_is_written_only_while_set() {
        let (mut sketch, _, relation) = sketch();
        let plain = serde_json::to_string(&sketch).expect("serialise");
        assert!(!plain.contains("suppressed"), "{plain}");

        sketch.set_suppressed(relation, true);
        let json = serde_json::to_string(&sketch).expect("serialise");
        assert_eq!(json.matches("\"suppressed\":true").count(), 1, "{json}");
        let back: SketchData = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, sketch);
        assert!(back.is_suppressed(relation));

        let unset: SketchData = serde_json::from_str(&plain).expect("parse");
        assert!(!unset.has_suppressed_constraint(), "absent reads as on");
    }
}
