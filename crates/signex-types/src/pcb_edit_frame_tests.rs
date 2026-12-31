//! A board read in the edit frame: from the origin, Y up, for a board
//! whose origin is not at the model's zero.

use serde_json::json;
use uuid::Uuid;

use crate::pcb::{PcbBoard, Point, RoomOutline};
use crate::pcb_origin::BoardOrigin;
use crate::pcb_sketch::BoardSketch;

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

/// The fixture board with its origin at (10, 80), neither coordinate
/// zero, and one of each other kind of board geometry: a zone with a
/// hole, a free arc and dimension, a baked sketch hole and V-score, and a
/// polygonal room beside the rectangle.
fn board_off_zero() -> PcbBoard {
    let mut board = board();
    board.options.origin = BoardOrigin::new(Point::new(10.0, 80.0));
    board.zones = serde_json::from_value(json!([{
        "uuid": Uuid::from_u128(0x50),
        "outline": [{"x": 12.0, "y": 70.0}, {"x": 22.0, "y": 70.0}, {"x": 22.0, "y": 60.0}],
        "holes": [[{"x": 14.0, "y": 68.0}, {"x": 16.0, "y": 68.0}, {"x": 16.0, "y": 66.0}]]
    }]))
    .expect("the fixture zone");
    board.free = serde_json::from_value(json!({
        "arcs": [{"uuid": Uuid::from_u128(0x60),
                  "start": {"x": 11.0, "y": 75.0}, "mid": {"x": 13.0, "y": 73.0},
                  "end": {"x": 15.0, "y": 75.0}}],
        "dimensions": [{"uuid": Uuid::from_u128(0x61),
                        "start": {"x": 20.0, "y": 50.0}, "end": {"x": 30.0, "y": 50.0},
                        "offset": 2.0, "text_at": {"x": 5.0, "y": 1.5}}]
    }))
    .expect("the fixture free primitives");
    board.sketch = Some(BoardSketch {
        holes: serde_json::from_value(json!([{"uuid": Uuid::from_u128(0x70),
            "position": {"x": 40.0, "y": 45.0}, "drill": 3.2}]))
        .expect("the fixture hole"),
        v_scores: serde_json::from_value(json!([{"uuid": Uuid::from_u128(0x71),
            "from": {"x": 10.0, "y": 60.0}, "to": {"x": 60.0, "y": 60.0},
            "depth_fraction": 0.33}]))
        .expect("the fixture V-score"),
        ..BoardSketch::default()
    });
    board.rooms.extend(
        serde_json::from_value::<Vec<_>>(json!([{
            "uuid": Uuid::from_u128(0x41), "name": "rf",
            "outline": {"Polygon": [{"x": 20.0, "y": 50.0}, {"x": 30.0, "y": 50.0},
                                    {"x": 30.0, "y": 60.0}]},
            "colour": "#996633"
        }]))
        .expect("the fixture polygonal room"),
    );
    board
}

/// #4115: with the origin at (10, 80) every kind of board point reads
/// x - 10 and 80 - y.
#[test]
fn every_kind_of_board_point_reads_from_an_origin_off_both_axes() {
    let read = board_in_edit_frame(&board_off_zero());
    assert_eq!(read.outline[0], Point::new(-10.0, 40.0));
    assert_eq!(read.footprints[0].position, Point::new(0.0, 10.0));
    assert_eq!(read.segments[0].end, Point::new(10.0, 20.0));
    assert_eq!(read.vias[0].position, Point::new(10.0, 20.0));
    assert_eq!(
        read.zones[0].outline,
        [
            Point::new(2.0, 10.0),
            Point::new(12.0, 10.0),
            Point::new(12.0, 20.0)
        ]
    );
    assert_eq!(
        read.zones[0].holes,
        [[
            Point::new(4.0, 12.0),
            Point::new(6.0, 12.0),
            Point::new(6.0, 14.0)
        ]]
    );
    let arc = &read.free.arcs[0];
    assert_eq!(
        [arc.start, arc.mid, arc.end],
        [
            Point::new(1.0, 5.0),
            Point::new(3.0, 7.0),
            Point::new(5.0, 5.0)
        ]
    );
    let dimension = &read.free.dimensions[0];
    assert_eq!(dimension.start, Point::new(10.0, 30.0));
    assert_eq!(dimension.end, Point::new(20.0, 30.0));
    let sketch = read.sketch.as_ref().expect("the baked sketch");
    assert_eq!(sketch.holes[0].position, Point::new(30.0, 35.0));
    assert_eq!(sketch.v_scores[0].from, Point::new(0.0, 20.0));
    assert_eq!(sketch.v_scores[0].to, Point::new(50.0, 20.0));
    assert_eq!(
        read.rooms[0].outline,
        RoomOutline::Rect {
            x_mm: -5.0,
            y_mm: 10.0,
            w_mm: 10.0,
            h_mm: 20.0,
        },
        "the rectangle keeps its least corner and size"
    );
    assert_eq!(
        read.rooms[1].outline,
        RoomOutline::Polygon(vec![
            Point::new(10.0, 30.0),
            Point::new(20.0, 30.0),
            Point::new(20.0, 20.0)
        ])
    );
}

/// #4115: what the module notes leave as stored stays so from an origin
/// off both axes: footprint-local pads, the options, a dimension's offset
/// side and `text_at`, and the parametric sketch; the source board is
/// unchanged.
#[test]
fn the_kept_fields_stay_as_stored_from_an_origin_off_both_axes() {
    let stored = board_off_zero();
    let read = board_in_edit_frame(&stored);
    assert_eq!(read.footprints[0].pads[0].position, Point::new(0.5, 0.25));
    assert_eq!(read.options, stored.options);
    let (kept, was) = (&read.free.dimensions[0], &stored.free.dimensions[0]);
    assert_eq!(kept.offset, was.offset);
    assert_eq!(kept.text_at, was.text_at);
    let sketch = |board: &PcbBoard| board.sketch.as_ref().map(|s| s.sketch.clone());
    assert_eq!(sketch(&read), sketch(&stored));
    assert_eq!(stored, board_off_zero(), "the source board is unchanged");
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
