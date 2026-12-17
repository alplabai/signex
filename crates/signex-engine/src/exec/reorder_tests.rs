//! Bring to Front / Send to Back on an item already there changes nothing:
//! no undo step, no dirty sheet.

use crate::command::ReorderDirection;
use crate::test_support::test_sheet;
use crate::*;
use signex_types::schematic::{SelectedItem, SelectedKind, Wire};
use uuid::Uuid;

fn wire(n: u128) -> Wire {
    Wire {
        uuid: Uuid::from_u128(n),
        ..Default::default()
    }
}

fn engine() -> Engine {
    let mut sheet = test_sheet();
    sheet.wires = vec![wire(1), wire(2), wire(3)];
    let mut engine = Engine::new(sheet).unwrap();
    engine.mark_saved();
    engine
}

fn order(engine: &Engine) -> Vec<u128> {
    engine
        .document()
        .wires
        .iter()
        .map(|w| w.uuid.as_u128())
        .collect()
}

fn reorder(engine: &mut Engine, n: u128, direction: ReorderDirection) -> CommandResult {
    let item = SelectedItem::new(Uuid::from_u128(n), SelectedKind::Wire);
    engine
        .execute(Command::ReorderObjects {
            items: vec![item],
            direction,
        })
        .unwrap()
}

#[test]
fn bringing_the_front_item_to_front_changes_nothing() {
    let mut engine = engine();
    let done = reorder(&mut engine, 3, ReorderDirection::ToFront);
    assert!(!done.changed);
    assert!(!engine.can_undo());
    assert!(engine.is_at_save_point());
    assert_eq!(order(&engine), [1, 2, 3]);
}

#[test]
fn sending_the_back_item_to_back_changes_nothing() {
    let mut engine = engine();
    let done = reorder(&mut engine, 1, ReorderDirection::ToBack);
    assert!(!done.changed);
    assert!(!engine.can_undo());
    assert!(engine.is_at_save_point());
}

#[test]
fn a_real_reorder_is_still_one_undo_step() {
    let mut engine = engine();
    assert!(reorder(&mut engine, 1, ReorderDirection::ToFront).changed);
    assert_eq!(order(&engine), [2, 3, 1]);
    engine.undo().unwrap();
    assert_eq!(order(&engine), [1, 2, 3]);
}

#[test]
fn just_above_the_item_below_it_changes_nothing() {
    let mut engine = engine();
    let done = reorder(
        &mut engine,
        2,
        ReorderDirection::JustAbove(Uuid::from_u128(1)),
    );
    assert!(!done.changed);
    assert!(!engine.can_undo());
}

#[test]
fn bringing_every_item_already_at_the_front_to_front_changes_nothing() {
    let mut engine = engine();
    let items = [2, 3]
        .map(|n| SelectedItem::new(Uuid::from_u128(n), SelectedKind::Wire))
        .to_vec();
    let done = engine
        .execute(Command::ReorderObjects {
            items,
            direction: ReorderDirection::ToFront,
        })
        .unwrap();
    assert!(!done.changed);
    assert!(!engine.can_undo());
    assert!(engine.is_at_save_point());
    assert_eq!(order(&engine), [1, 2, 3]);
}

#[test]
fn would_move_says_whether_the_reorder_changes_any_order() {
    let engine = engine();
    let wires = |ns: &[u128]| -> Vec<SelectedItem> {
        ns.iter()
            .map(|n| SelectedItem::new(Uuid::from_u128(*n), SelectedKind::Wire))
            .collect()
    };
    let (front, back) = (ReorderDirection::ToFront, ReorderDirection::ToBack);
    assert!(!engine.reorder_would_move(&wires(&[3]), front));
    assert!(!engine.reorder_would_move(&wires(&[2, 3]), front));
    assert!(!engine.reorder_would_move(&wires(&[1]), back));
    assert!(engine.reorder_would_move(&wires(&[1]), front));
    assert!(engine.reorder_would_move(&wires(&[3]), back));
    assert_eq!(order(&engine), [1, 2, 3], "asking does not move anything");
}
