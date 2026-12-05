//! The timing diagram (#3522) through the drawing commands: place and undo,
//! move, a quarter turn about the selection centre, the refused mirror, the
//! lock and a placed copy.

use crate::*;
use signex_types::object_id::SequentialIds;
use signex_types::schematic::{Point, SchDrawing, SchTimingDiagram, SelectedKind};
use uuid::Uuid;

/// Not an id `SequentialIds` hands out early, so a fresh id is never this.
const DIAGRAM_ID: u128 = 0xd1a6_0000;

fn diagram() -> SchDrawing {
    let mut t = SchTimingDiagram::new(
        Uuid::from_u128(DIAGRAM_ID),
        Point::new(10.0, 20.0),
        "{ signal: [{ name: \"clk\", wave: \"p...\" }] }".to_string(),
        [40.0, 10.0],
    );
    t.name = "spi-read".to_string();
    SchDrawing::TimingDiagram(t)
}

fn placed(drawing: SchDrawing) -> Engine {
    let mut engine = Engine::new(SchematicSheet::default()).expect("engine");
    engine
        .execute(Command::PlaceSchDrawing { drawing })
        .expect("placed");
    engine
}

fn the_diagram(engine: &Engine) -> &SchTimingDiagram {
    match &engine.document().drawings[0] {
        SchDrawing::TimingDiagram(t) => t,
        other => panic!("a timing diagram, got {other:?}"),
    }
}

fn item(d: &SchDrawing) -> SelectedItem {
    SelectedItem::new(d.uuid(), SelectedKind::Drawing)
}

fn transform(engine: &mut Engine, transform: SelectionTransform) -> Result<(), EngineError> {
    engine
        .execute(Command::TransformSelection {
            items: vec![item(&diagram())],
            centre: Point::new(0.0, 0.0),
            transform,
            keep_wires: false,
        })
        .map(|_| ())
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

#[test]
fn a_diagram_places_and_undoes_as_one_step() {
    let mut engine = placed(diagram());
    assert_eq!(engine.document().drawings, vec![diagram()]);
    engine.undo().expect("undo");
    assert!(engine.document().drawings.is_empty());
}

#[test]
fn a_move_shifts_the_box_and_keeps_everything_else() {
    let mut engine = placed(diagram());
    engine
        .execute(Command::MoveSelection {
            items: vec![item(&diagram())],
            dx: 2.54,
            dy: -1.27,
            keep_wires: false,
            wiring: signex_types::corner::DragWiringMode::Auto,
        })
        .expect("moved");
    let t = the_diagram(&engine);
    assert!(
        close(t.position, Point::new(12.54, 18.73)),
        "{:?}",
        t.position
    );
    let SchDrawing::TimingDiagram(before) = diagram() else {
        unreachable!()
    };
    assert_eq!(
        (t.rotation, &t.source, &t.name),
        (0, &before.source, &before.name)
    );
}

/// A clockwise quarter turn about the origin steps the turn, carries the
/// box's centre round the origin and swaps its sides; four are none.
#[test]
fn a_quarter_turn_steps_the_rotation_about_the_centre() {
    let mut engine = placed(diagram());
    let centre = the_diagram(&engine).centre();
    transform(&mut engine, SelectionTransform::RotateClockwise).expect("turned");
    let t = the_diagram(&engine);
    assert_eq!(t.rotation, 1);
    assert!(
        close(t.centre(), Point::new(-centre.y, centre.x)),
        "{:?}",
        t.centre()
    );
    assert_eq!(t.drawn_size(), (10.0, 40.0));
    for _ in 0..3 {
        transform(&mut engine, SelectionTransform::RotateClockwise).expect("turned");
    }
    let t = the_diagram(&engine);
    assert_eq!(t.rotation, 0);
    assert!(
        close(t.position, Point::new(10.0, 20.0)),
        "{:?}",
        t.position
    );
    transform(&mut engine, SelectionTransform::RotateCounterclockwise).expect("turned");
    assert_eq!(the_diagram(&engine).rotation, 3);
}

/// Q-S6: a mirror is refused with its reason, and nothing moves.
#[test]
fn a_mirror_is_refused_and_nothing_moves() {
    let mut engine = placed(diagram());
    for axis in [MirrorAxis::Horizontal, MirrorAxis::Vertical] {
        let error = match transform(&mut engine, SelectionTransform::Mirror(axis)) {
            Err(error @ EngineError::TimingDiagramMirrorRefused) => error,
            other => panic!("refused: {other:?}"),
        };
        assert!(error.to_string().contains("timing diagram"), "{error}");
        assert_eq!(engine.document().drawings, vec![diagram()]);
    }
}

#[test]
fn a_locked_diagram_refuses_a_move_and_names_itself() {
    let mut engine = placed(diagram());
    engine
        .execute(Command::SetItemLocked {
            item: item(&diagram()),
            locked: true,
        })
        .expect("locked");
    let refused = engine.execute(Command::MoveSelection {
        items: vec![item(&diagram())],
        dx: 5.0,
        dy: 0.0,
        keep_wires: false,
        wiring: signex_types::corner::DragWiringMode::Auto,
    });
    let error = match refused {
        Err(error @ EngineError::ItemLocked { .. }) => error,
        other => panic!("refused: {other:?}"),
    };
    assert!(error.to_string().contains("timing diagram"), "{error}");
}

/// A payload holding a diagram places a copy under a fresh id, moved by the
/// paste point, with its source, name and bindings.
#[test]
fn a_payload_places_a_copy_under_a_fresh_id() {
    let mut fragment = SchematicSheet::default();
    fragment.drawings.push(diagram());
    let payload = PlacementPayload::new(fragment);
    let commands = payload
        .place_commands(Point::new(5.0, 5.0), &mut SequentialIds::default())
        .expect("commands");
    let [Command::PlaceSchDrawing { drawing }] = commands.as_slice() else {
        panic!("one drawing placed: {commands:?}");
    };
    let SchDrawing::TimingDiagram(copy) = drawing else {
        panic!("a timing diagram: {drawing:?}");
    };
    let SchDrawing::TimingDiagram(source) = diagram() else {
        unreachable!()
    };
    assert_ne!(copy.uuid, source.uuid);
    assert!(
        close(copy.position, Point::new(15.0, 25.0)),
        "{:?}",
        copy.position
    );
    assert_eq!(
        (&copy.source, &copy.name, &copy.bindings),
        (&source.source, &source.name, &source.bindings)
    );
}
