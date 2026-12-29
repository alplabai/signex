//! What each Align row plans: one command with the moves, or none.

use signex_types::schematic::{Point, SchematicSheet, SelectedKind, Symbol};
use uuid::Uuid;

use super::*;

/// Parts 1..=n at `at`, and the selection of them all.
fn parts(at: &[(f64, f64)]) -> (Engine, Vec<SelectedItem>) {
    let symbols: Vec<Symbol> = (1u128..)
        .zip(at)
        .map(|(n, (x, y))| Symbol {
            uuid: Uuid::from_u128(n),
            position: Point::new(*x, *y),
            ..Default::default()
        })
        .collect();
    let items = (symbols.iter())
        .map(|s| SelectedItem::new(s.uuid, SelectedKind::Symbol))
        .collect();
    let sheet = SchematicSheet {
        symbols,
        ..Default::default()
    };
    (Engine::new(sheet).expect("an engine"), items)
}

/// The moves of `to` as (part, dx, dy), in the command's order.
fn moves(at: &[(f64, f64)], to: AlignTo) -> Vec<(u128, f64, f64)> {
    let (engine, items) = parts(at);
    match align_command(&engine, &items, to, true, 2.0) {
        None => Vec::new(),
        Some(Command::MoveEach {
            moves, keep_wires, ..
        }) => {
            assert!(keep_wires, "the caller's choice is passed on");
            let plain = |(item, dx, dy): (SelectedItem, f64, f64)| (item.uuid.as_u128(), dx, dy);
            moves.into_iter().map(plain).collect()
        }
        Some(other) => panic!("not a move: {other:?}"),
    }
}

const THREE: [(f64, f64); 3] = [(10.0, 30.0), (0.0, 0.0), (2.0, 10.0)];

#[test]
fn each_align_row_moves_the_parts_to_its_line() {
    let cases = [
        (AlignTo::Left, vec![(1, -10.0, 0.0), (3, -2.0, 0.0)]),
        (AlignTo::Right, vec![(2, 10.0, 0.0), (3, 8.0, 0.0)]),
        (AlignTo::Top, vec![(1, 0.0, -30.0), (3, 0.0, -10.0)]),
        (AlignTo::Bottom, vec![(2, 0.0, 30.0), (3, 0.0, 20.0)]),
        (
            AlignTo::HorizontalCenters,
            vec![(1, -5.0, 0.0), (2, 5.0, 0.0), (3, 3.0, 0.0)],
        ),
        (
            AlignTo::VerticalCenters,
            vec![(1, 0.0, -15.0), (2, 0.0, 15.0), (3, 0.0, 5.0)],
        ),
        (AlignTo::DistributeHorizontally, vec![(3, 3.0, 0.0)]),
        (AlignTo::DistributeVertically, vec![(3, 0.0, 5.0)]),
    ];
    for (to, expected) in cases {
        assert_eq!(moves(&THREE, to), expected, "{to:?}");
    }
}

#[test]
fn two_parts_are_not_distributed_and_one_goes_only_to_the_grid() {
    let two = [(0.0, 0.0), (10.0, 5.0)];
    assert!(moves(&two, AlignTo::DistributeHorizontally).is_empty());
    assert!(moves(&two, AlignTo::DistributeVertically).is_empty());
    let one = [(4.5, 7.25)];
    assert!(moves(&one, AlignTo::Left).is_empty());
    assert_eq!(moves(&one, AlignTo::Grid), [(1, -0.5, 0.75)]);
}

#[test]
fn parts_already_in_line_plan_no_command() {
    let (engine, items) = parts(&[(4.0, 0.0), (4.0, 8.0)]);
    assert!(align_command(&engine, &items, AlignTo::Left, false, 2.0).is_none());
}
