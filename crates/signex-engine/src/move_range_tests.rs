//! A move whose result a sheet could not store is refused whole (#4028).

use crate::*;
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{Point, SelectedKind, Symbol};
use uuid::Uuid;

/// R1 at (10, 10) and R2 at (20, 10).
fn engine() -> Engine {
    let symbol = |n: u128| Symbol {
        uuid: Uuid::from_u128(n),
        reference: format!("R{n}"),
        position: Point::new(10.0 * n as f64, 10.0),
        unit: 1,
        ..Default::default()
    };
    let sheet = SchematicSheet {
        symbols: vec![symbol(1), symbol(2)],
        ..Default::default()
    };
    Engine::new(sheet).expect("engine")
}

fn item(n: u128) -> SelectedItem {
    SelectedItem::new(Uuid::from_u128(n), SelectedKind::Symbol)
}

fn move_by(dx: f64, dy: f64) -> Command {
    Command::MoveSelection {
        items: vec![item(1)],
        dx,
        dy,
        keep_wires: true,
        wiring: DragWiringMode::Auto,
    }
}

/// Refused, with the sheet, revision and history as they were.
fn assert_refused_whole(engine: &mut Engine, cmd: Command) {
    let before = serde_json::to_value(engine.document()).expect("serialises");
    let revision = engine.revision();
    let undo = engine.can_undo();
    let result = engine.execute(cmd);
    assert!(
        matches!(result, Err(EngineError::CoordinateOutOfRange)),
        "{result:?}"
    );
    assert_eq!(
        serde_json::to_value(engine.document()).expect("serialises"),
        before,
        "the sheet changed"
    );
    assert_eq!(engine.revision(), revision, "the revision moved");
    assert_eq!(engine.can_undo(), undo, "an undo entry was written");
}

/// 1e16 mm takes x past the nanometre range (and past the µm key's i64);
/// two applies of 1e308 would make it infinite. Both are refused.
#[test]
fn a_move_past_the_storable_range_is_refused_whole() {
    let mut engine = engine();
    assert_refused_whole(&mut engine, move_by(1e16, 0.0));
    assert_refused_whole(&mut engine, move_by(0.0, -1e16));
    assert_refused_whole(&mut engine, move_by(1e308, 0.0));
}

#[test]
fn a_non_finite_offset_is_refused_whole() {
    let mut engine = engine();
    assert_refused_whole(&mut engine, move_by(f64::NAN, 0.0));
    assert_refused_whole(&mut engine, move_by(0.0, f64::INFINITY));
}

#[test]
fn a_move_each_past_the_storable_range_is_refused_whole() {
    let mut engine = engine();
    assert_refused_whole(
        &mut engine,
        Command::MoveEach {
            moves: vec![(item(1), 5.0, 0.0), (item(2), 1e16, 0.0)],
            keep_wires: false,
            wiring: DragWiringMode::Auto,
        },
    );
}

/// A large move that still lands inside the range is applied as before.
#[test]
fn a_large_storable_move_still_applies() {
    let mut engine = engine();
    engine.execute(move_by(1e12, 0.0)).expect("moved");
    assert_eq!(engine.document().symbols[0].position.x, 10.0 + 1e12);
    assert!(engine.can_undo());
}
