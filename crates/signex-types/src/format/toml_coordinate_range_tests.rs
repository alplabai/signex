//! #3755: an nm length in a TOML section that a save could not write back
//! (the ends of the `i64` range) is refused at load, as in the TSV rows,
//! instead of loading and making every later save fail.

use uuid::Uuid;

use super::tests::empty_board;
use super::*;
use crate::pcb::{PadShape, PadType, PcbBoard, Point, Room, RoomOutline};
use crate::pcb_arc::TrackArc;
use crate::pcb_length::{LengthGroup, LengthTopology};
use crate::pcb_options::{BoardGrid, BoardGuide, BoardOrigin, BoardSheet, GuideKind, MARK_COLORS};
use crate::pcb_panel::BoardPanel;

const OUT_OF_RANGE: &str = "9223372036854775807";

/// Save `board`, put [`OUT_OF_RANGE`] where `nm` was written and load it.
fn load_with_out_of_range(board: PcbBoard, nm: &str) -> FormatError {
    let text = SnxPcb::new(board).write_string().expect("writes");
    assert_eq!(
        text.matches(nm).count(),
        1,
        "{nm} is not unique in:\n{text}"
    );
    SnxPcb::parse(&text.replacen(nm, OUT_OF_RANGE, 1)).unwrap_err()
}

fn assert_out_of_range(err: &FormatError, block: &str, field: &str) {
    assert!(
        matches!(
            err,
            FormatError::CoordinateOutOfRange { block: b, field: f, .. } if b == block && f == field
        ),
        "want {block}.{field}, got {err}"
    );
}

#[test]
fn an_out_of_range_board_option_length_is_refused_on_load() {
    let mut board = empty_board();
    board.options.guides.push(BoardGuide::new(
        Uuid::from_u128(1),
        GuideKind::Vertical,
        Point::new(1.234567, 0.0),
    ));
    let err = load_with_out_of_range(board, "1234567");
    assert_out_of_range(&err, "board_options.guides", "x");

    let mut board = empty_board();
    board.options.grids.push(BoardGrid {
        uuid: Uuid::from_u128(2),
        name: "fine".into(),
        step_mm: 0.125,
        origin: Point::new(2.345678, 0.0),
        color: MARK_COLORS[1],
        components: true,
        non_components: false,
    });
    let err = load_with_out_of_range(board, "2345678");
    assert_out_of_range(&err, "board_options.grids", "origin_x");

    let mut board = empty_board();
    board.options.sheet = BoardSheet {
        from_board: false,
        origin: Point::new(0.0, 0.0),
        width: 345.678912,
        height: 297.0,
    };
    let err = load_with_out_of_range(board, "345678912");
    assert_out_of_range(&err, "board_options.sheet", "width");

    let mut board = empty_board();
    board.options.origin = BoardOrigin::new(Point::new(4.567891, 0.0));
    let err = load_with_out_of_range(board, "4567891");
    assert_out_of_range(&err, "board_options.origin", "x");
}

#[test]
fn an_out_of_range_free_arc_or_pad_length_is_refused_on_load() {
    let mut board = empty_board();
    board.free.arcs.push(TrackArc {
        uuid: Uuid::from_u128(11),
        start: Point::new(5.678912, 2.0),
        mid: Point::new(3.0, 1.0),
        end: Point::new(4.5, 2.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 0,
        locked: false,
        end_cap: Default::default(),
    });
    let err = load_with_out_of_range(board, "5678912");
    assert_out_of_range(&err, "free.arcs", "start_x");

    let mut board = empty_board();
    board.free.pads.push(crate::pcb::Pad {
        uuid: Uuid::from_u128(12),
        number: "1".into(),
        pad_type: PadType::Smd,
        shape: PadShape::Rect,
        position: Point::new(6.789123, 1.0),
        size: Point::new(1.5, 2.0),
        drill: None,
        layers: vec!["TopCopper".into()],
        net: None,
        roundrect_ratio: 0.0,
        trapezoid_delta: Default::default(),
        custom_outline: Vec::new(),
        rotation: 0.0,
        net_locked: false,
        thermal: Default::default(),
        mask: Default::default(),
        layer_sizes: None,
        removed_rings: Vec::new(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    });
    let err = load_with_out_of_range(board, "6789123");
    assert_out_of_range(&err, "free.pads", "x");
}

#[test]
fn an_out_of_range_panel_length_is_refused_on_load() {
    let mut board = empty_board();
    board.options.panel = Some(BoardPanel {
        spacing_y: 3.456789,
        ..BoardPanel::default()
    });
    let err = load_with_out_of_range(board, "3456789");
    assert_out_of_range(&err, "board_options.panel", "spacing_y");
}

#[test]
fn an_out_of_range_length_group_length_is_refused_on_load() {
    let group = |target_mm, tolerance_mm| LengthGroup {
        uuid: Uuid::from_u128(21),
        name: "DDR_DQ".into(),
        target_mm,
        tolerance_mm,
        topology: LengthTopology::FlyBy,
        members: vec!["DDR_DQ0".into()],
        skew_mm: None,
    };
    let mut board = empty_board();
    board.options.length_groups = vec![group(28.123456, 0.25)];
    let err = load_with_out_of_range(board, "28123456");
    assert_out_of_range(&err, "board_options.length_groups", "target");

    let mut board = empty_board();
    board.options.length_groups = vec![group(28.5, 0.345678)];
    let err = load_with_out_of_range(board, "345678");
    assert_out_of_range(&err, "board_options.length_groups", "tolerance");
}

#[test]
fn an_out_of_range_room_length_is_refused_on_load() {
    let rect = |x_mm| {
        Room::drawn(
            Uuid::from_u128(1),
            "dcdc".into(),
            "#A058C8",
            RoomOutline::Rect {
                x_mm,
                y_mm: 2.0,
                w_mm: 24.0,
                h_mm: 33.0,
            },
        )
    };
    let mut board = empty_board();
    board.rooms = vec![rect(7.891234)];
    let err = load_with_out_of_range(board, "7891234");
    assert_out_of_range(&err, "rooms", "x");

    let mut board = empty_board();
    board.rooms = vec![Room::drawn(
        Uuid::from_u128(2),
        "amp".into(),
        "#409C58",
        RoomOutline::Polygon(vec![
            Point::new(0.0, 0.0),
            Point::new(8.912345, 0.0),
            Point::new(10.0, 6.0),
        ]),
    )];
    let err = load_with_out_of_range(board, "8912345");
    assert_out_of_range(&err, "rooms", "points");

    let mut board = empty_board();
    let mut room = rect(20.0);
    room.margin_mm = 0.912345;
    board.rooms = vec![room];
    let err = load_with_out_of_range(board, "912345");
    assert_out_of_range(&err, "rooms", "margin");
}
