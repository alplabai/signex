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
    assert_refused_whole_with(engine, cmd, |e| {
        matches!(e, EngineError::CoordinateOutOfRange)
    });
}

/// [`assert_refused_whole`] for a turn, refused on its result.
fn assert_turn_refused_whole(engine: &mut Engine, cmd: Command) {
    assert_refused_whole_with(engine, cmd, |e| {
        matches!(e, EngineError::TransformOutOfRange)
    });
}

fn assert_refused_whole_with(
    engine: &mut Engine,
    cmd: Command,
    expected: impl Fn(&EngineError) -> bool,
) {
    let before = serde_json::to_value(engine.document()).expect("serialises");
    let revision = engine.revision();
    let undo = engine.can_undo();
    let result = engine.execute(cmd);
    assert!(matches!(&result, Err(e) if expected(e)), "{result:?}");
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

/// R1 and R2 with a Net Blanket whose far corner is at `far_x` mm. The
/// directive is built from its file form, so a later field takes its default.
fn engine_with_blanket_to(far_x: f64) -> Engine {
    let mut engine = engine();
    let mut blanket: signex_types::schematic::SchDirective =
        serde_json::from_value(serde_json::json!({
            "type": "blanket",
            "uuid": Uuid::from_u128(9),
            "start": Point::new(0.0, 0.0),
            "end": Point::new(10.0, 10.0),
        }))
        .expect("a blanket");
    blanket.map_points(|p| if p.x > 5.0 { Point::new(far_x, p.y) } else { p });
    let mut sheet = engine.document().clone();
    sheet.directives.push(blanket);
    engine.set_document(sheet);
    engine
}

/// #4359: the guard counts sheet directives too, as the copy list does. A
/// blanket near the limit refuses a move that would take the sheet past it,
/// a small move still applies, and a directive point that is not finite
/// refuses every move.
#[test]
fn a_directive_near_the_limit_bounds_a_move() {
    let mut engine = engine_with_blanket_to(9.1e12);
    assert_refused_whole(&mut engine, move_by(2e11, 0.0));
    engine
        .execute(move_by(1.0, 0.0))
        .expect("a small move applies");

    let mut engine = engine_with_blanket_to(f64::NAN);
    assert_refused_whole(&mut engine, move_by(1.0, 0.0));
}

/// A large move that still lands inside the range is applied as before.
#[test]
fn a_large_storable_move_still_applies() {
    let mut engine = engine();
    engine.execute(move_by(1e12, 0.0)).expect("moved");
    assert_eq!(engine.document().symbols[0].position.x, 10.0 + 1e12);
    assert!(engine.can_undo());
}

fn move_to(x: f64, y: f64) -> Command {
    Command::MoveSymbolAbsolute {
        symbol_id: Uuid::from_u128(1),
        x,
        y,
    }
}

/// A move to X/Y past the range, or to a value that is not a number, is
/// refused; one inside it applies.
#[test]
fn a_move_to_xy_past_the_storable_range_is_refused_whole() {
    let mut engine = engine();
    assert_refused_whole(&mut engine, move_to(1e16, 0.0));
    assert_refused_whole(&mut engine, move_to(0.0, f64::NAN));
    assert_refused_whole(&mut engine, move_to(f64::INFINITY, 0.0));
    engine.execute(move_to(1e12, 5.0)).expect("moved");
    assert_eq!(engine.document().symbols[0].position, Point::new(1e12, 5.0));
}

fn mirror_about(centre: Point) -> Command {
    Command::TransformSelection {
        items: vec![item(1)],
        centre,
        transform: SelectionTransform::Mirror(MirrorAxis::Horizontal),
        keep_wires: false,
    }
}

/// A mirror about a far centre lands R1 at 2e13 mm, past the range; about
/// a centre that is not finite it lands nowhere. Both are refused whole; a
/// mirror about a centre on the sheet applies.
#[test]
fn a_transform_past_the_storable_range_is_refused_whole() {
    let mut engine = engine();
    assert_turn_refused_whole(&mut engine, mirror_about(Point::new(1e13, 0.0)));
    assert_turn_refused_whole(&mut engine, mirror_about(Point::new(f64::NAN, 0.0)));
    assert_turn_refused_whole(&mut engine, mirror_about(Point::new(f64::INFINITY, 0.0)));
    engine
        .execute(mirror_about(Point::new(5.0, 10.0)))
        .expect("mirrored");
    assert_eq!(engine.document().symbols[0].position, Point::new(0.0, 10.0));
    assert!(engine.can_undo());
}

/// A turn refused on its result put the sheet back whole, so connectivity
/// did not change: its revision stays, and no net or ERC recompute follows.
#[test]
fn a_refused_transform_leaves_the_connectivity_revision() {
    let mut engine = engine();
    let connectivity = engine.connectivity_revision();
    assert_turn_refused_whole(&mut engine, mirror_about(Point::new(1e13, 0.0)));
    assert_eq!(engine.connectivity_revision(), connectivity);
}

/// A harness wire standing at x = 9e12 mm, 1e12 mm long: a quarter turn
/// about its middle lays it from 8.5e12 to 9.5e12 mm, past the range.
#[test]
fn a_rotate_in_place_past_the_storable_range_is_refused_whole() {
    let mut engine = engine();
    let mut sheet = engine.document().clone();
    sheet
        .harness
        .wires
        .push(signex_types::schematic::HarnessWire {
            uuid: Uuid::from_u128(7),
            start: Point::new(9e12, 0.0),
            end: Point::new(9e12, 1e12),
            locked: false,
        });
    engine.set_document(sheet);
    let rotate = Command::RotateSelection {
        items: vec![SelectedItem::new(
            Uuid::from_u128(7),
            SelectedKind::HarnessWire,
        )],
        angle_degrees: 90.0,
        keep_wires: false,
    };
    assert_turn_refused_whole(&mut engine, rotate);
}
