//! #2693: a polygon room's corners edited on the canvas, and Delete on
//! selected rooms, each one undo step through the board engine.

use serde_json::json;
use signex_types::pcb::room::CornerEdit;
use signex_types::pcb::{PcbBoard, Point, Room, RoomOutline, RoomSource};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::*;
use crate::pcb::BoardEngine;

const ROOM: u128 = 100;
const SHEET: u128 = 0xA;

/// R1 on the room's sheet at (5, 5); a triangle room round it.
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::nil(),
        "footprints": [{
            "uuid": Uuid::from_u128(1), "reference": "R1",
            "position": {"x": 5.0, "y": 5.0}, "layer": "TopCopper",
            "schematic_link": {"sheet": [Uuid::from_u128(SHEET)],
                               "units": [Uuid::from_u128(1001)]},
        }],
    }))
    .unwrap();
    let mut room = Room::drawn(Uuid::from_u128(ROOM), "r".into(), "#A058C8", triangle());
    room.source = Some(RoomSource {
        sheet: InstancePath::from_chain(vec![Uuid::from_u128(SHEET)]),
        channel: None,
    });
    board.rooms.push(room);
    board
}

fn triangle() -> RoomOutline {
    RoomOutline::Polygon(vec![
        Point::new(0.0, 0.0),
        Point::new(20.0, 0.0),
        Point::new(10.0, 20.0),
    ])
}

fn id() -> Uuid {
    Uuid::from_u128(ROOM)
}

/// Run `edit` on the room; the corners it leaves.
fn edited(engine: &mut BoardEngine, edit: CornerEdit) -> Vec<Point> {
    let command = corner_edit(engine.board(), id(), edit)
        .expect("allowed")
        .expect("a change");
    engine.execute(command).expect("runs");
    engine.board().rooms[0].outline.corners()
}

/// Each corner edit is one undo step, undone and redone exactly; the
/// room's part stays where it was.
#[test]
fn each_corner_edit_is_one_undo_step() {
    let edits = [
        CornerEdit::Move {
            index: 2,
            to: Point::new(12.0, 25.0),
        },
        CornerEdit::Insert {
            after: 0,
            at: Point::new(10.0, -3.0),
        },
    ];
    for edit in edits {
        let mut engine = BoardEngine::new(board(), 1);
        let before = engine.board().clone();
        let after = edited(&mut engine, edit);
        assert_ne!(after, triangle().corners(), "{edit:?}");
        assert_eq!(engine.undo_len(), 1, "{edit:?}: one step");
        assert_eq!(engine.board().footprints, before.footprints, "{edit:?}");
        engine.undo().expect("undo");
        assert_eq!(engine.board().rooms, before.rooms, "{edit:?}");
        engine.redo().expect("redo");
        assert_eq!(engine.board().rooms[0].outline.corners(), after, "{edit:?}");
    }
    let mut engine = BoardEngine::new(board(), 1);
    let added = edited(
        &mut engine,
        CornerEdit::Insert {
            after: 2,
            at: Point::new(0.0, 15.0),
        },
    );
    assert_eq!(added.len(), 4);
    let removed = edited(&mut engine, CornerEdit::Remove { index: 1 });
    assert_eq!(
        removed,
        vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 20.0),
            Point::new(0.0, 15.0)
        ]
    );
    assert_eq!(engine.undo_len(), 2);
    engine.undo().expect("undo");
    assert_eq!(engine.board().rooms[0].outline.corners(), added);
}

/// A triangle keeps its three corners; a locked room and a rectangle take
/// no corner edit; a move onto the same point changes nothing.
#[test]
fn a_corner_edit_the_room_cannot_take_is_refused() {
    let mut b = board();
    assert_eq!(
        corner_edit(&b, id(), CornerEdit::Remove { index: 0 }),
        Err(BoardCommandError::RoomTooFewCorners(id()))
    );
    let same = CornerEdit::Move {
        index: 0,
        to: Point::new(0.0, 0.0),
    };
    assert_eq!(corner_edit(&b, id(), same), Ok(None));
    let onto_next = CornerEdit::Move {
        index: 0,
        to: Point::new(20.0, 0.0),
    };
    assert_eq!(
        corner_edit(&b, id(), onto_next),
        Err(BoardCommandError::RoomInvalid { field: "outline" })
    );
    let moved = CornerEdit::Move {
        index: 0,
        to: Point::new(1.0, 1.0),
    };
    b.rooms[0].locked = true;
    assert_eq!(
        corner_edit(&b, id(), moved),
        Err(BoardCommandError::RoomLocked(id()))
    );
    b.rooms[0].locked = false;
    b.rooms[0].outline = RoomOutline::rect_between(Point::ZERO, Point::new(4.0, 4.0));
    assert_eq!(
        corner_edit(&b, id(), moved),
        Err(BoardCommandError::RoomInvalid { field: "shape" })
    );
    assert_eq!(
        corner_edit(&b, Uuid::from_u128(7), moved),
        Err(BoardCommandError::RoomNotFound(Uuid::from_u128(7)))
    );
}

/// Delete removes the room alone, as one undo step: its part stays.
#[test]
fn deleting_a_room_leaves_its_parts_and_is_one_undo_step() {
    let mut engine = BoardEngine::new(board(), 1);
    let before = engine.board().clone();
    let commands = remove_commands(engine.board(), &[id()]).expect("allowed");
    engine.execute_batch(commands).expect("runs");
    assert!(engine.board().rooms.is_empty());
    assert_eq!(engine.board().footprints, before.footprints);
    assert_eq!(engine.undo_len(), 1);
    engine.undo().expect("undo");
    assert_eq!(engine.board().rooms, before.rooms);
    engine.redo().expect("redo");
    assert!(engine.board().rooms.is_empty());

    let mut locked = board();
    locked.rooms[0].locked = true;
    assert_eq!(
        remove_commands(&locked, &[id()]),
        Err(BoardCommandError::RoomLocked(id()))
    );
    assert_eq!(
        remove_commands(&locked, &[Uuid::from_u128(7)]),
        Err(BoardCommandError::RoomNotFound(Uuid::from_u128(7)))
    );
}
