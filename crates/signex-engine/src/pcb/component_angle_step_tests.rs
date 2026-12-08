//! #3672: a Rotation asked to land on the board's angle step is the nearest
//! multiple of the step, stored in 0..360. The angle is taken into 0..360
//! first, so a tie goes to the larger angle there; with the step Off, or
//! not asked, the angle is exact.

use std::collections::BTreeSet;

use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::AngleStep;
use uuid::Uuid;

use super::*;
use crate::pcb::BoardCommand;
use crate::pcb::tests::{FP_A, board, id};

fn one() -> BTreeSet<Uuid> {
    [id(FP_A)].into_iter().collect()
}

fn with_step(step: AngleStep) -> PcbBoard {
    let mut b = board();
    b.options.angle_step = step;
    b
}

/// The rotation FP_A is given for `value` on `b`; `None` when it is already
/// there.
fn turned(b: &PcbBoard, value: f64, snap: RotationSnap) -> Option<f64> {
    let field = LocationField::Rotation;
    let built = location_commands_snapped(b, &one(), field, value, snap);
    match built.unwrap().as_slice() {
        [] => None,
        [BoardCommand::Rotate { degrees, .. }] => Some(*degrees),
        other => panic!("one turn, got {other:?}"),
    }
}

/// The bits of a turn: +0.0 is `Some(0)`, -0.0 is not.
fn bits(turn: Option<f64>) -> Option<u64> {
    turn.map(f64::to_bits)
}

#[test]
fn a_rotation_rounds_to_the_nearest_multiple_of_the_step() {
    let b = with_step(AngleStep::Deg15);
    assert_eq!(turned(&b, 37.0, RotationSnap::BoardStep), Some(30.0));
    assert_eq!(turned(&b, 38.0, RotationSnap::BoardStep), Some(45.0));
    let b = with_step(AngleStep::Deg5);
    assert_eq!(turned(&b, 91.2, RotationSnap::BoardStep), Some(90.0));
    let b = with_step(AngleStep::Deg1);
    assert_eq!(turned(&b, 12.6, RotationSnap::BoardStep), Some(13.0));
}

#[test]
fn a_tie_goes_to_the_larger_angle_in_one_turn() {
    let b = with_step(AngleStep::Deg15);
    assert_eq!(turned(&b, 7.5, RotationSnap::BoardStep), Some(15.0));
    // -7.5 is 352.5 in one turn; its tie goes up to 360, stored as 0.
    assert_eq!(bits(turned(&b, -7.5, RotationSnap::BoardStep)), Some(0));
    let b = with_step(AngleStep::Deg90);
    assert_eq!(turned(&b, 45.0, RotationSnap::BoardStep), Some(90.0));
}

#[test]
fn a_rotation_wraps_into_one_turn_after_rounding() {
    let b = with_step(AngleStep::Deg15);
    let zero = bits(turned(&b, 359.0, RotationSnap::BoardStep));
    assert_eq!(zero, Some(0), "359 rounds to 360, stored as +0");
    assert_eq!(turned(&b, -100.0, RotationSnap::BoardStep), Some(255.0));
    assert_eq!(turned(&b, 404.0, RotationSnap::BoardStep), Some(45.0));
}

#[test]
fn with_the_step_off_or_not_asked_the_angle_is_exact() {
    let off = with_step(AngleStep::Off);
    assert_eq!(turned(&off, 37.0, RotationSnap::BoardStep), Some(37.0));
    assert_eq!(turned(&off, -90.0, RotationSnap::BoardStep), Some(270.0));
    let on = with_step(AngleStep::Deg15);
    assert_eq!(turned(&on, 37.0, RotationSnap::Exact), Some(37.0));
    let plain = location_commands(&on, &one(), LocationField::Rotation, 37.0);
    let plain = plain.unwrap();
    assert!(
        matches!(plain.as_slice(), [BoardCommand::Rotate { degrees, .. }] if *degrees == 37.0),
        "location_commands keeps the angle: {plain:?}"
    );
}

#[test]
fn a_rotation_that_rounds_onto_the_current_one_makes_no_command() {
    let mut b = with_step(AngleStep::Deg15);
    if let Some(fp) = b.footprints.iter_mut().find(|f| f.uuid == id(FP_A)) {
        fp.rotation = 30.0;
    }
    assert_eq!(turned(&b, 33.0, RotationSnap::BoardStep), None);
}

#[test]
fn x_and_y_are_not_touched_by_the_step() {
    let b = with_step(AngleStep::Deg90);
    let snap = RotationSnap::BoardStep;
    let built = location_commands_snapped(&b, &one(), LocationField::X, 4.3, snap);
    let commands = built.unwrap();
    assert!(
        matches!(commands.as_slice(), [BoardCommand::MoveFootprint { to, .. }] if to.x == 4.3),
        "{commands:?}"
    );
}
