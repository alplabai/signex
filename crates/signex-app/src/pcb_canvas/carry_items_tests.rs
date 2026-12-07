//! #3611: a dimension on a pad's rim or drill hole follows the drag
//! preview as the drop moves it, for a part's pad (the drag carries the
//! part, not the pad) and for a free pad's hole (the drag carries the pad,
//! not its hole).

use std::collections::BTreeSet;

use signex_engine::pcb::draw::new_circle_dimension;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::{board_after_move, carried_board};

const U1: Uuid = Uuid::from_u128(0x100);
const ROUND: Uuid = Uuid::from_u128(0x101);
const FREE: Uuid = Uuid::from_u128(0x300);
const PART_RIM: u128 = 0x40;
const PART_HOLE: u128 = 0x41;
const FREE_RIM: u128 = 0x42;
const FREE_HOLE: u128 = 0x43;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn thru(id: Uuid, at: (f64, f64), size: f64, drill: f64) -> serde_json::Value {
    serde_json::json!({
        "uuid": id, "number": "1", "pad_type": "thru", "shape": "circle",
        "position": {"x": at.0, "y": at.1}, "size": {"x": size, "y": size},
        "drill": {"diameter": drill}, "layers": ["TopCopper", "BottomCopper"], "net": null
    })
}

fn circle_dimension(board: &PcbBoard, kind: DimensionKind, n: u128, at: Point) -> BoardDimension {
    let overlay = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
    new_circle_dimension(kind, board, Uuid::from_u128(n), at, overlay)
        .unwrap_or_else(|| panic!("{kind:?} at {at:?}: a circle there"))
}

/// U1 at (10, 10) with a round through pad (1.6 mm, drill 0.8) at its
/// origin, and a free round pad (2 mm, drill 1) at (50, 10); a diameter on
/// each rim and a radial on each drill hole.
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [
            {"uuid": U1, "reference": "U1", "position": {"x": 10.0, "y": 10.0},
             "layer": "TopCopper", "pads": [thru(ROUND, (0.0, 0.0), 1.6, 0.8)]}
        ],
        "free": {"pads": [thru(FREE, (50.0, 10.0), 2.0, 1.0)]}
    }))
    .unwrap();
    let dimensions = [
        circle_dimension(&board, DimensionKind::Diameter, PART_RIM, p(10.9, 10.0)),
        circle_dimension(&board, DimensionKind::Radial, PART_HOLE, p(10.45, 10.0)),
        circle_dimension(&board, DimensionKind::Diameter, FREE_RIM, p(51.05, 10.0)),
        circle_dimension(&board, DimensionKind::Radial, FREE_HOLE, p(50.45, 10.0)),
    ];
    assert_eq!(dimensions[0].measures, Some(ROUND));
    assert_ne!(dimensions[1].measures, Some(ROUND), "the part pad's drill");
    assert_eq!(dimensions[2].measures, Some(FREE));
    assert_ne!(dimensions[3].measures, Some(FREE), "the free pad's drill");
    board.free.dimensions.extend(dimensions);
    board
}

/// Where dimension `n` starts on `board`, when it is there.
fn start_of(board: &PcbBoard, n: u128) -> Option<Point> {
    let all = &board.free.dimensions;
    let found = all.iter().find(|d| d.uuid == Uuid::from_u128(n));
    found.map(|d| d.start)
}

#[test]
fn a_dragged_parts_pad_dimensions_follow_the_preview_and_the_drop() {
    let board = board();
    let carried: BTreeSet<Uuid> = [U1].into();
    let delta = p(5.0, 2.0);
    let moved_pad = p(15.0, 12.0);
    let drawn = carried_board(&board, &carried, &[], delta);
    let after = board_after_move(&board, &carried, &[], delta);
    for n in [PART_RIM, PART_HOLE] {
        let shown = start_of(&drawn, n);
        assert!(
            shown.is_some_and(|s| close(s, moved_pad)),
            "{n:#x}: the preview draws it on the moved pad, {shown:?}"
        );
        let dropped = start_of(&after, n);
        assert!(
            dropped.is_some_and(|s| close(s, moved_pad)),
            "{n:#x}: the moved board has it on the moved pad, {dropped:?}"
        );
    }
}

#[test]
fn a_dragged_free_pads_hole_dimension_follows_like_its_rim() {
    let board = board();
    let carried: BTreeSet<Uuid> = [FREE].into();
    let delta = p(0.0, 5.0);
    let moved_pad = p(50.0, 15.0);
    let drawn = carried_board(&board, &carried, &[], delta);
    let after = board_after_move(&board, &carried, &[], delta);
    for n in [FREE_RIM, FREE_HOLE] {
        let shown = start_of(&drawn, n);
        assert!(
            shown.is_some_and(|s| close(s, moved_pad)),
            "{n:#x}: the preview draws it on the moved pad, {shown:?}"
        );
        let dropped = start_of(&after, n);
        assert!(
            dropped.is_some_and(|s| close(s, moved_pad)),
            "{n:#x}: the moved board has it on the moved pad, {dropped:?}"
        );
    }
}
