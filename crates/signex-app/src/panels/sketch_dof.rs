//! The sketch's DOF state as the canvas chip, the Sketch DOF section and its
//! card all read it (mockup row 179), the one conflict count they and the
//! canvas badge show, the constraints the conflict list names, and the
//! conflict the card suggests removing.

use signex_sketch::id::ConstraintId;

/// How many conflicts the sketch has (#3242): the last solve's
/// over-constrained constraints, else one for an edit the solver refused
/// (Caner 2026-11-25; mockup rows 179 and 187 read "1 conflict" for it,
/// listing what it fights under it). The canvas badge, the DOF chip and
/// card and the board's section title all show this number.
pub fn conflict_count(over_constraints: usize, rejected_edit: bool) -> usize {
    if over_constraints > 0 {
        over_constraints
    } else {
        usize::from(rejected_edit)
    }
}

/// The constraints the conflict list names, each once: the last solve's
/// over-constrained constraints in the order given, then the last rejected
/// edit's that are not among them (#3242).
pub fn conflict_ids(
    solved: impl IntoIterator<Item = ConstraintId>,
    rejected: impl IntoIterator<Item = ConstraintId>,
) -> Vec<ConstraintId> {
    let mut ids: Vec<ConstraintId> = Vec::new();
    for id in solved.into_iter().chain(rejected) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// One reading of the last solve, so the chip, the section pill and the DOF
/// card never disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchDof {
    /// [`conflict_count`] conflicts: the solve's over-constrained
    /// constraints, or one rejected edit, with the last good solve kept.
    Over {
        conflicts: usize,
    },
    /// `dof` free degrees of freedom, the free motions' count.
    Under {
        dof: usize,
    },
    Full,
}

impl SketchDof {
    /// The state of a solve with `over_constraints` over-constrained
    /// constraints and `free_dof` free degrees of freedom, after an edit
    /// that was (`rejected_edit`) or was not refused.
    pub fn of(over_constraints: usize, rejected_edit: bool, free_dof: usize) -> Self {
        let conflicts = conflict_count(over_constraints, rejected_edit);
        if conflicts > 0 {
            return Self::Over { conflicts };
        }
        if free_dof > 0 {
            return Self::Under { dof: free_dof };
        }
        Self::Full
    }
}

/// The conflicting constraint the DOF card suggests removing: the first
/// conflict row still in the sketch, a dimension first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConflictSuggestion {
    pub constraint: ConstraintId,
    /// The constraint kind's name, as the constraint menu shows it.
    pub kind_name: signex_i18n::MessageId,
    /// A dimension, so Convert to reference applies.
    pub dimension: bool,
}

#[cfg(test)]
mod tests {
    use super::{ConstraintId, SketchDof, conflict_count, conflict_ids};

    #[test]
    fn a_solve_conflict_counts_its_constraints() {
        assert_eq!(SketchDof::of(2, true, 4), SketchDof::Over { conflicts: 2 });
    }

    #[test]
    fn a_rejected_edit_is_one_conflict_even_on_a_free_sketch() {
        assert_eq!(SketchDof::of(0, true, 4), SketchDof::Over { conflicts: 1 });
    }

    #[test]
    fn free_motions_make_it_under_and_none_make_it_full() {
        assert_eq!(SketchDof::of(0, false, 4), SketchDof::Under { dof: 4 });
        assert_eq!(SketchDof::of(0, false, 0), SketchDof::Full);
    }

    /// #3242: the badge counts with the card, so a rejected edit that
    /// names three constraints is one conflict there too.
    #[test]
    fn the_conflict_count_is_the_cards() {
        assert_eq!(conflict_count(0, true), 1);
        assert_eq!(conflict_count(3, true), 3);
        assert_eq!(conflict_count(0, false), 0);
        for (over, rejected) in [(0, true), (3, true), (2, false), (0, false)] {
            let card = match SketchDof::of(over, rejected, 4) {
                SketchDof::Over { conflicts } => conflicts,
                _ => 0,
            };
            assert_eq!(card, conflict_count(over, rejected), "{over} {rejected}");
        }
    }

    /// #3242: a constraint both the solve and the rejected edit name is
    /// listed once.
    #[test]
    fn the_listed_constraints_are_each_named_once_solve_first() {
        let (a, b, c) = (
            ConstraintId::new(),
            ConstraintId::new(),
            ConstraintId::new(),
        );
        assert_eq!(conflict_ids([a, b], [b, c, c]), vec![a, b, c]);
        assert_eq!(conflict_ids([], [c, a]), vec![c, a]);
        assert!(conflict_ids([], []).is_empty());
    }
}
