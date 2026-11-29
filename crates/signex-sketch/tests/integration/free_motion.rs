//! Mockup row 179: the solve counts the sketch's free degrees of freedom
//! and names the motions they are, for the Properties DOF card.

use crate::common::{self, Sketch};

use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::solver::FullSolveOutput;
use signex_sketch::solver::dof::{DofColor, RANK_TOL, entity_colours};
use signex_sketch::solver::free_motion::{self, MotionKind, PointMove};
use signex_sketch::solver::linalg::QrDecomposition;
use signex_sketch::solver::residual::ResolvedParams;

fn constrain(s: &mut Sketch, kind: ConstraintKind) {
    s.data.constraints.push(Constraint {
        id: ConstraintId::new(),
        kind,
        suppressed: false,
    });
}

fn solve(s: &Sketch) -> FullSolveOutput {
    common::solver()
        .solve(&s.data, &ResolvedParams::new())
        .expect("solves")
}

/// How each free motion of `out` moves, in order.
fn kinds(out: &FullSolveOutput) -> Vec<MotionKind> {
    out.free_motions.motions.iter().map(|m| m.kind).collect()
}

/// A line from `(0, 0)` to `(5, 0)` held horizontal, at 5 mm.
fn horizontal_line(s: &mut Sketch) -> (SketchEntityId, SketchEntityId) {
    let p1 = s.add_point(0.0, 0.0);
    let p2 = s.add_point(5.0, 0.0);
    let line = s.add_line(p1, p2);
    constrain(s, ConstraintKind::Horizontal { line });
    constrain(
        s,
        ConstraintKind::DistancePtPt {
            p1,
            p2,
            target: DimTarget::Literal(5.0),
        },
    );
    (p1, p2)
}

#[test]
fn an_anchored_dimensioned_line_has_no_free_motion() {
    let mut s = Sketch::new();
    let (p1, _) = horizontal_line(&mut s);
    constrain(&mut s, ConstraintKind::Fixed { point: p1 });
    let out = solve(&s);
    assert_eq!(out.free_motions.dof, 0);
    assert!(
        out.free_motions.motions.is_empty(),
        "{:?}",
        out.free_motions
    );
}

/// #3242: two free translations, one along X and one along Y, each moving
/// both ends.
#[test]
fn a_dimensioned_line_without_an_anchor_slides_along_x_and_along_y() {
    let mut s = Sketch::new();
    let (p1, p2) = horizontal_line(&mut s);
    let out = solve(&s);
    assert_eq!(out.free_motions.dof, 2);
    assert_eq!(
        kinds(&out),
        [MotionKind::SlideX, MotionKind::SlideY],
        "{:?}",
        out.free_motions
    );
    let mut both = vec![p1, p2];
    both.sort_by_key(|id| id.0);
    for motion in &out.free_motions.motions {
        let mut moved = motion.entities.clone();
        moved.sort_by_key(|id| id.0);
        assert_eq!(moved, both);
        assert_eq!(motion.moves.len(), 2, "{motion:?}");
    }
}

#[test]
fn an_anchored_horizontal_line_without_a_length_slides_its_end_along_x() {
    let mut s = Sketch::new();
    let p1 = s.add_point(0.0, 0.0);
    let p2 = s.add_point(5.0, 0.0);
    let line = s.add_line(p1, p2);
    constrain(&mut s, ConstraintKind::Fixed { point: p1 });
    constrain(&mut s, ConstraintKind::Horizontal { line });
    let out = solve(&s);
    assert_eq!(out.free_motions.dof, 1);
    let [motion] = out.free_motions.motions.as_slice() else {
        panic!("one motion: {:?}", out.free_motions);
    };
    assert_eq!(motion.entities, vec![p2]);
    assert_eq!(motion.kind, MotionKind::SlideX, "{motion:?}");
    let [PointMove { entity, dx, dy }] = motion.moves.as_slice() else {
        panic!("one point moves: {motion:?}");
    };
    assert_eq!(*entity, p2);
    assert!(
        (dx.abs() - 1.0).abs() < 1e-9 && dy.abs() < 1e-9,
        "{dx}, {dy}"
    );
}

/// #3242: a free point slides along X and along Y, one motion each.
#[test]
fn a_point_nothing_constrains_slides_along_x_and_along_y() {
    let mut s = Sketch::new();
    let p1 = s.add_point(0.0, 0.0);
    let (q1, _) = horizontal_line(&mut s);
    constrain(&mut s, ConstraintKind::Fixed { point: q1 });
    let out = solve(&s);
    assert_eq!(out.free_motions.dof, 2);
    assert_eq!(
        kinds(&out),
        [MotionKind::SlideX, MotionKind::SlideY],
        "{:?}",
        out.free_motions
    );
    for motion in &out.free_motions.motions {
        assert_eq!(motion.entities, vec![p1]);
    }
}

/// #3242: a point held on a slanted line that does not move slides along
/// that line.
#[test]
fn a_point_on_a_line_slides_along_its_line() {
    let mut s = Sketch::new();
    let a = s.add_point(0.0, 0.0);
    let b = s.add_point(4.0, 3.0);
    let line = s.add_line(a, b);
    constrain(&mut s, ConstraintKind::Fixed { point: a });
    constrain(&mut s, ConstraintKind::Fixed { point: b });
    let p = s.add_point(2.0, 1.5);
    constrain(&mut s, ConstraintKind::PointOnLine { point: p, line });
    let out = solve(&s);
    assert_eq!(out.free_motions.dof, 1, "{:?}", out.free_motions);
    let [motion] = out.free_motions.motions.as_slice() else {
        panic!("one motion: {:?}", out.free_motions);
    };
    assert_eq!(motion.entities, vec![p]);
    assert_eq!(motion.kind, MotionKind::SlideAlongLine { line });
}

/// #3242: a line pinned at its start with a length turns about its start.
#[test]
fn a_line_pinned_at_one_end_rotates_about_its_start() {
    let mut s = Sketch::new();
    let start = s.add_point(0.0, 0.0);
    let end = s.add_point(5.0, 0.0);
    s.add_line(start, end);
    constrain(&mut s, ConstraintKind::Fixed { point: start });
    constrain(
        &mut s,
        ConstraintKind::DistancePtPt {
            p1: start,
            p2: end,
            target: DimTarget::Literal(5.0),
        },
    );
    let out = solve(&s);
    assert_eq!(out.free_motions.dof, 1, "{:?}", out.free_motions);
    let [motion] = out.free_motions.motions.as_slice() else {
        panic!("one motion: {:?}", out.free_motions);
    };
    assert_eq!(motion.entities, vec![end]);
    assert_eq!(motion.kind, MotionKind::Rotate { about: start });
}

/// #3242: a circle about a fixed centre with no radius changes size.
#[test]
fn a_circle_with_a_free_radius_changes_size() {
    let mut s = Sketch::new();
    let centre = s.add_point(0.0, 0.0);
    let circle = s.add_circle(centre, 2.0);
    constrain(&mut s, ConstraintKind::Fixed { point: centre });
    let out = solve(&s);
    assert_eq!(out.free_motions.dof, 1, "{:?}", out.free_motions);
    let [motion] = out.free_motions.motions.as_slice() else {
        panic!("one motion: {:?}", out.free_motions);
    };
    assert_eq!(motion.entities, vec![circle]);
    assert!(motion.moves.is_empty(), "no point moves: {motion:?}");
    assert_eq!(motion.kind, MotionKind::ChangeSize);
}

/// The rank keeps the DOF analysis's absolute threshold: a pivot above it
/// counts however large the other entries are, as in the QR rank, so a
/// scaled Jacobian does not read one DOF more on the card than the pill.
#[test]
fn the_rank_counts_a_small_pivot_next_to_large_entries() {
    let jacobian = vec![vec![1.0e3, 0.0], vec![0.0, 5.0e-7]];
    let qr = QrDecomposition::new(&jacobian).expect("factors");
    assert_eq!(qr.rank(RANK_TOL), 2);
    assert_eq!(free_motion::rank(&jacobian, 2), 2);
    let singular = vec![vec![1.0e3, 0.0], vec![0.0, 1.0e-12]];
    assert_eq!(free_motion::rank(&singular, 2), 1);
}

/// On a well-conditioned sketch the DOF card counts free degrees of freedom
/// exactly when the colours mark a point under-constrained.
#[test]
fn the_card_and_the_colours_agree_on_whether_anything_is_free() {
    let mut anchored = Sketch::new();
    let (p1, _) = horizontal_line(&mut anchored);
    constrain(&mut anchored, ConstraintKind::Fixed { point: p1 });
    let mut loose = Sketch::new();
    horizontal_line(&mut loose);
    for (sketch, free) in [(&anchored, false), (&loose, true)] {
        let out = solve(sketch);
        let under = out.colours.values().any(|c| *c == DofColor::Under);
        assert_eq!(out.free_motions.dof > 0, free, "{:?}", out.free_motions);
        assert_eq!(under, free, "{:?}", out.colours);
    }
}

/// The DOF colours keep the QR rank (Caner, 2026-11-24): on a near-dependent
/// Jacobian whose small entries add up past `RANK_TOL` in the QR but stay
/// under it as row-reduction pivots, the free point stays Full as on trunk,
/// while the free motions still list the motion the row reduction leaves.
#[test]
fn a_near_dependent_set_keeps_the_qr_colour_and_lists_its_motion() {
    let mut s = Sketch::new();
    let p1 = s.add_point(0.0, 0.0);
    let p2 = s.add_point(5.0, 0.0);
    let line = s.add_line(p1, p2);
    constrain(&mut s, ConstraintKind::Fixed { point: p1 });
    constrain(&mut s, ConstraintKind::Horizontal { line });
    let out = solve(&s);
    assert_eq!(out.result.state.len(), 2, "p2's x and y are the state");
    // Four rows of 6e-10 on one column: each pivot is under RANK_TOL, their
    // QR diagonal 1.2e-9 is over it.
    let small = 6.0e-10;
    let mut jacobian = vec![vec![1.0, 0.0]];
    jacobian.extend((0..4).map(|_| vec![0.0, small]));
    let qr = QrDecomposition::new(&jacobian).expect("factors");
    assert_eq!(qr.rank(RANK_TOL), 2);
    assert_eq!(free_motion::rank(&jacobian, 2), 1);

    let colours = entity_colours(
        &s.data,
        &out.result,
        &jacobian,
        &out.result.index,
        &ResolvedParams::new(),
    );
    assert_eq!(colours.get(&p2), Some(&DofColor::Full), "{colours:?}");

    let motions = free_motion::free_motions(&out.result, &jacobian, &s.data);
    assert_eq!(motions.dof, 1, "{motions:?}");
    let [motion] = motions.motions.as_slice() else {
        panic!("one motion: {motions:?}");
    };
    assert_eq!(motion.entities, vec![p2]);
}
