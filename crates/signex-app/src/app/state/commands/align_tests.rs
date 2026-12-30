//! What an align command plans from its operands: whether wires follow, the
//! grid, and what stays for a lock.

use signex_engine::Command;
use signex_types::schematic::{Point, SchematicSheet, Symbol};
use uuid::Uuid;

use super::*;

const FREE: Uuid = Uuid::from_u128(1);
const LOCKED: Uuid = Uuid::from_u128(2);

/// A free part at (11, 0) and a locked one at (50, 4), on a sheet of grid 2.
fn engine() -> Engine {
    let part = |uuid, x, y, locked| Symbol {
        uuid,
        reference: if locked { "R2" } else { "R1" }.into(),
        position: Point::new(x, y),
        locked,
        ..Default::default()
    };
    let sheet = SchematicSheet {
        symbols: vec![part(FREE, 11.0, 0.0, false), part(LOCKED, 50.0, 4.0, true)],
        grid_mm: 2.0,
        ..Default::default()
    };
    Engine::new(sheet).expect("an engine")
}

fn plan(ids: &[Uuid], more: &[(&str, OperandValue)], to: AlignTo) -> SheetPlan {
    let ids = ("ids", OperandValue::Targets(ids.to_vec()));
    let operands: OperandValues = std::iter::once(&ids)
        .chain(more)
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect();
    align_on_sheet(&engine(), Path::new("a.snxsch"), &operands, to).expect("a plan")
}

/// The first move of the one command planned, and whether wires follow.
fn first_move(plan: &SheetPlan) -> (f64, f64, bool) {
    let [
        Command::MoveEach {
            moves, keep_wires, ..
        },
    ] = plan.commands.as_slice()
    else {
        panic!("not one move: {:?}", plan.commands);
    };
    let (_, dx, dy) = moves[0];
    (dx, dy, *keep_wires)
}

#[test]
fn wires_follow_unless_the_call_says_not() {
    let keeps =
        |more: &[(&str, OperandValue)]| first_move(&plan(&[FREE, LOCKED], more, AlignTo::Right)).2;
    assert!(keeps(&[]));
    assert!(keeps(&[("keep_wires", OperandValue::Bool(true))]));
    assert!(!keeps(&[("keep_wires", OperandValue::Bool(false))]));
}

#[test]
fn the_grid_is_the_sheets_own_unless_the_call_gives_one() {
    let (dx, dy, _) = first_move(&plan(&[FREE], &[], AlignTo::Grid));
    assert!((dx - 1.0).abs() < 1e-9 && dy.abs() < 1e-9, "({dx}, {dy})");
    let five = [("grid_spacing", OperandValue::Length(5.0))];
    let (dx, _, _) = first_move(&plan(&[FREE], &five, AlignTo::Grid));
    assert!((dx + 1.0).abs() < 1e-9, "{dx}");
}

/// The locked part sets the line; the answer names it. The run says so itself
/// while something moves, and the plan does when nothing is left to move.
#[test]
fn a_locked_part_stays_is_named_and_sets_the_line() {
    let planned = plan(&[FREE, LOCKED], &[], AlignTo::Right);
    assert_eq!(first_move(&planned).0, 39.0);
    assert!(planned.notices.is_empty(), "{:?}", planned.notices);
    let SheetAnswer::Planned(answer) = &planned.answer else {
        panic!("{:?}", planned.answer);
    };
    assert_eq!(answer["skipped"], serde_json::json!([]), "it need not move");

    let planned = plan(&[FREE, LOCKED], &[], AlignTo::Left);
    assert!(planned.commands.is_empty(), "{:?}", planned.commands);
    assert_eq!(planned.notices.len(), 1, "{:?}", planned.notices);
    let SheetAnswer::Planned(answer) = &planned.answer else {
        panic!("{:?}", planned.answer);
    };
    assert_eq!(answer["skipped"], serde_json::json!(["R2"]));
}

#[test]
fn objects_already_in_line_plan_nothing_and_say_nothing() {
    let planned = plan(&[FREE], &[], AlignTo::Left);
    assert!(planned.commands.is_empty() && planned.notices.is_empty());
}
