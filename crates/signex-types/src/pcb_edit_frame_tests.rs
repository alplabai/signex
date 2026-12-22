//! A board read in the edit frame: from the origin, Y up, for a board
//! whose origin is not at the model's zero.

use serde_json::json;
use uuid::Uuid;

use crate::pcb::{PcbBoard, Point, RoomOutline};
use crate::pcb_origin::BoardOrigin;

use super::board_in_edit_frame;

/// The 50 x 40 mm outline (0, 40)-(50, 80) with its origin at (0, 80),
/// as a new board's bottom-left corner: a footprint at (10, 70), a track,
/// a via and a room.
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "outline": [
            {"x": 0.0, "y": 40.0}, {"x": 50.0, "y": 40.0},
            {"x": 50.0, "y": 80.0}, {"x": 0.0, "y": 80.0}
        ],
        "footprints": [{
            "uuid": Uuid::from_u128(0x10), "reference": "R1", "value": "10k",
            "footprint_id": "R_0603", "position": {"x": 10.0, "y": 70.0},
            "layer": "TopCopper",
            "pads": [{"uuid": Uuid::from_u128(0x11), "number": "1", "pad_type": "smd",
                      "shape": "rect", "position": {"x": 0.5, "y": 0.25},
                      "size": {"x": 1.0, "y": 1.0}, "drill": null,
                      "layers": ["TopCopper"], "net": null}]
        }],
        "segments": [{"uuid": Uuid::from_u128(0x20),
                      "start": {"x": 10.0, "y": 70.0}, "end": {"x": 20.0, "y": 60.0}}],
        "vias": [{"uuid": Uuid::from_u128(0x30), "position": {"x": 20.0, "y": 60.0}}]
    }))
    .expect("the fixture board");
    board.options.origin = BoardOrigin::new(Point::new(0.0, 80.0));
    board.rooms = serde_json::from_value(json!([{
        "uuid": Uuid::from_u128(0x40), "name": "dcdc",
        "outline": {"Rect": {"x_mm": 5.0, "y_mm": 50.0, "w_mm": 10.0, "h_mm": 20.0}},
        "colour": "#336699"
    }]))
    .expect("the fixture room");
    board
}

#[test]
fn board_points_read_from_the_origin_with_y_up() {
    let read = board_in_edit_frame(&board());
    assert_eq!(
        read.outline,
        [
            Point::new(0.0, 40.0),
            Point::new(50.0, 40.0),
            Point::new(50.0, 0.0),
            Point::new(0.0, 0.0),
        ]
    );
    assert_eq!(read.footprints[0].position, Point::new(10.0, 10.0));
    assert_eq!(read.segments[0].start, Point::new(10.0, 10.0));
    assert_eq!(read.segments[0].end, Point::new(20.0, 20.0));
    assert_eq!(read.vias[0].position, Point::new(20.0, 20.0));
}

#[test]
fn a_footprints_own_frame_the_options_and_the_stored_board_are_kept() {
    let stored = board();
    let read = board_in_edit_frame(&stored);
    assert_eq!(read.footprints[0].pads[0].position, Point::new(0.5, 0.25));
    assert_eq!(read.options, stored.options, "the origin itself stays");
    assert_eq!(stored.footprints[0].position, Point::new(10.0, 70.0));
}

/// A rectangle's least corner in a Y-up frame is its stored lower edge.
#[test]
fn a_room_rectangle_keeps_its_least_corner_and_size() {
    let read = board_in_edit_frame(&board());
    assert_eq!(
        read.rooms[0].outline,
        RoomOutline::Rect {
            x_mm: 5.0,
            y_mm: 10.0,
            w_mm: 10.0,
            h_mm: 20.0,
        }
    );
}
