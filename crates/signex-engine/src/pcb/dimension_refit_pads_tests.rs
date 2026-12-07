//! #3611: a radial, diameter or centre-mark dimension on a pad's rim or
//! its drill hole, a footprint pad or a free one. One click places it; it
//! follows the pad when the footprint moves, turns or flips, in the edit's
//! own undo step; a locked one stays; the link survives a save and a
//! reload; a pad that is not round offers no circle. Where a drill edge and
//! a rim compete, the nearer edge wins and a tie goes to the drill.

use signex_types::format::SnxPcb;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::dimension_refit::circle_by_id;
use super::draw::{new_circle_dimension, place_item};
use super::{BoardCommand, BoardEngine, BoardItem};

const U1: Uuid = Uuid::from_u128(0x100);
const ROUND: Uuid = Uuid::from_u128(0x101);
const RECT: Uuid = Uuid::from_u128(0x102);
const OVAL: Uuid = Uuid::from_u128(0x103);
const U2: Uuid = Uuid::from_u128(0x200);
const TURNED: Uuid = Uuid::from_u128(0x201);
const FREE: Uuid = Uuid::from_u128(0x300);
const EVEN: Uuid = Uuid::from_u128(0x301);

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

fn overlay() -> PcbLayer {
    PcbLayer::Technical(TechnicalLayer::SilkscreenTop)
}

fn thru(id: Uuid, at: (f64, f64), size: f64, drill: f64) -> serde_json::Value {
    serde_json::json!({
        "uuid": id, "number": "1", "pad_type": "thru", "shape": "circle",
        "position": {"x": at.0, "y": at.1}, "size": {"x": size, "y": size},
        "drill": {"diameter": drill}, "layers": ["TopCopper", "BottomCopper"], "net": null
    })
}

/// U1 at (10, 10) on top: a round through pad (1.6 mm, drill 0.8) at its
/// origin, a rectangular SMD pad at (3, 0) and an oval through pad at
/// (6, 0). U2 at (30, 10) on the bottom side, turned 90 degrees: a round
/// through pad at (2, 0) in its frame. A free round pad (2 mm, drill 1)
/// at (50, 10), and a free pad at (70, 10) whose drill edge and rim lie
/// 0.25 mm either side of (70.5, 10).
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [
            {"uuid": U1, "reference": "U1", "position": {"x": 10.0, "y": 10.0},
             "layer": "TopCopper",
             "pads": [
                thru(ROUND, (0.0, 0.0), 1.6, 0.8),
                {"uuid": RECT, "number": "2", "pad_type": "smd", "shape": "rect",
                 "position": {"x": 3.0, "y": 0.0}, "size": {"x": 1.0, "y": 0.6},
                 "drill": null, "layers": ["TopCopper"], "net": null},
                {"uuid": OVAL, "number": "3", "pad_type": "thru", "shape": "oval",
                 "position": {"x": 6.0, "y": 0.0}, "size": {"x": 2.0, "y": 1.2},
                 "drill": {"diameter": 0.6, "shape": "oval"},
                 "layers": ["TopCopper", "BottomCopper"], "net": null}
             ]},
            {"uuid": U2, "reference": "U2", "position": {"x": 30.0, "y": 10.0},
             "rotation": 90.0, "layer": "BottomCopper",
             "pads": [thru(TURNED, (2.0, 0.0), 1.6, 0.8)]}
        ],
        "free": {"pads": [thru(FREE, (50.0, 10.0), 2.0, 1.0), thru(EVEN, (70.0, 10.0), 1.5, 0.5)]}
    }))
    .unwrap()
}

fn engine() -> BoardEngine {
    BoardEngine::new(board(), 1)
}

fn circle_dimension(board: &PcbBoard, kind: DimensionKind, n: u128, at: Point) -> BoardDimension {
    new_circle_dimension(kind, board, Uuid::from_u128(n), at, overlay())
        .unwrap_or_else(|| panic!("{kind:?} at {at:?}: a circle there"))
}

fn place(engine: &mut BoardEngine, dimension: &BoardDimension) {
    let item = BoardItem::Dimension(dimension.clone());
    engine.execute(place_item(item)).expect("placed");
}

fn dimension(engine: &BoardEngine, id: u128) -> BoardDimension {
    let all = &engine.board().free.dimensions;
    let found = all.iter().find(|d| d.uuid == Uuid::from_u128(id));
    found.expect("on the board").clone()
}

fn snapshot(engine: &BoardEngine) -> String {
    serde_json::to_string(engine.board()).unwrap()
}

/// Where `pad` of `footprint` sits on `board` now.
fn pad_centre(board: &PcbBoard, footprint: Uuid, pad: Uuid) -> Point {
    let fp = board
        .footprints
        .iter()
        .find(|f| f.uuid == footprint)
        .unwrap();
    let pad = fp.pads.iter().find(|p| p.uuid == pad).unwrap();
    pcb_geom::pad_world_center(fp, pad).unwrap().to_mm()
}

#[test]
fn one_click_puts_a_diameter_on_a_round_pad_and_a_radial_on_its_drill() {
    let board = board();
    let rim = circle_dimension(&board, DimensionKind::Diameter, 0x40, p(10.9, 10.0));
    assert_eq!(rim.measures, Some(ROUND), "the pad's rim");
    assert!(close(rim.start, p(10.0, 10.0)), "{:?}", rim.start);
    assert!(close(rim.end, p(10.8, 10.0)), "{:?}", rim.end);
    assert_eq!(rim.value_text(), "⌀1.60mm");

    let hole = circle_dimension(&board, DimensionKind::Radial, 0x41, p(10.45, 10.0));
    let named = hole.measures.expect("the drill is named");
    assert_ne!(named, ROUND, "the drill, not the rim");
    assert!(close(hole.start, p(10.0, 10.0)), "{:?}", hole.start);
    assert_eq!(hole.value_text(), "R0.40mm");
    let found = circle_by_id(&board, named).expect("the drill is found by its id");
    assert!((found.radius - 0.4).abs() < 1e-9 && close(found.centre, p(10.0, 10.0)));

    let free = circle_dimension(&board, DimensionKind::Diameter, 0x42, p(51.05, 10.0));
    assert_eq!(free.measures, Some(FREE), "a free pad's rim");
    assert_eq!(free.value_text(), "⌀2.00mm");
    let free_hole = circle_dimension(&board, DimensionKind::CenterMark, 0x43, p(50.45, 10.0));
    assert_ne!(free_hole.measures, Some(FREE), "a free pad's drill");
    assert!(close(free_hole.start, p(50.0, 10.0)));
}

#[test]
fn a_pad_that_is_not_round_offers_no_circle() {
    let board = board();
    for kind in [
        DimensionKind::Radial,
        DimensionKind::Diameter,
        DimensionKind::CenterMark,
    ] {
        // The rectangular pad's edge, and the oval pad's long end and its
        // slotted drill's end.
        for at in [p(13.5, 10.0), p(16.95, 10.0), p(16.55, 10.0)] {
            let d = new_circle_dimension(kind, &board, Uuid::from_u128(0x44), at, overlay());
            assert!(d.is_none(), "{kind:?} at {at:?}: {d:?}");
        }
    }
}

#[test]
fn the_nearer_edge_wins_and_a_tie_goes_to_the_drill() {
    let board = board();
    let kind = DimensionKind::Diameter;
    // 0.15 mm off the drill edge (r 0.4), 0.25 mm off the rim (r 0.8).
    let d = circle_dimension(&board, kind, 0x45, p(10.55, 10.0));
    assert_eq!(d.value_text(), "⌀0.80mm", "the drill is nearer");
    // 0.25 mm off the drill edge, 0.15 mm off the rim.
    let d = circle_dimension(&board, kind, 0x45, p(10.65, 10.0));
    assert_eq!(d.value_text(), "⌀1.60mm", "the rim is nearer");
    assert_eq!(d.measures, Some(ROUND));
    // Exactly 0.25 mm off both the drill edge (r 0.25) and the rim (r 0.75).
    let d = circle_dimension(&board, kind, 0x45, p(70.5, 10.0));
    assert_eq!(d.value_text(), "⌀0.50mm", "a tie goes to the drill");
    assert_ne!(d.measures, Some(EVEN));
}

/// Two edges within a nanometre (the storage unit) of a click are a tie,
/// and the drill wins it. A pad at x = 15.6 clicked at 16.1 is 0.25 mm off
/// both edges, but in f64 the drill edge comes out 0.2500000000000018 away
/// and the rim 0.24999999999999822.
#[test]
fn a_tie_within_a_nanometre_goes_to_the_drill() {
    const ODD: Uuid = Uuid::from_u128(0x302);
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(2),
        "free": {"pads": [thru(ODD, (15.6, 10.0), 1.5, 0.5)]}
    }))
    .unwrap();
    let d = circle_dimension(&board, DimensionKind::Diameter, 0x46, p(16.1, 10.0));
    assert_eq!(d.value_text(), "⌀0.50mm", "a tie goes to the drill");
    assert_ne!(d.measures, Some(ODD));
}

#[test]
fn a_footprint_move_takes_both_dimensions_in_its_step_and_undo_takes_all_back() {
    let mut engine = engine();
    let rim = circle_dimension(engine.board(), DimensionKind::Diameter, 0x50, p(10.9, 10.0));
    let hole = circle_dimension(engine.board(), DimensionKind::Radial, 0x51, p(10.45, 10.0));
    place(&mut engine, &rim);
    place(&mut engine, &hole);
    let before = snapshot(&engine);
    let steps = engine.undo_len();
    engine
        .execute(BoardCommand::MoveFootprint {
            footprint: U1,
            to: p(15.0, 12.0),
        })
        .unwrap();
    assert_eq!(engine.undo_len(), steps + 1, "one step for all three");
    let moved_rim = dimension(&engine, 0x50);
    assert!(
        close(moved_rim.start, p(15.0, 12.0)),
        "{:?}",
        moved_rim.start
    );
    assert!(close(moved_rim.end, p(15.8, 12.0)), "{:?}", moved_rim.end);
    assert_eq!(moved_rim.value_text(), "⌀1.60mm");
    let moved_hole = dimension(&engine, 0x51);
    assert!(
        close(moved_hole.start, p(15.0, 12.0)),
        "{:?}",
        moved_hole.start
    );
    assert!(close(moved_hole.end, p(15.4, 12.0)), "{:?}", moved_hole.end);
    assert_eq!(moved_hole.value_text(), "R0.40mm");
    engine.undo().unwrap();
    assert_eq!(
        snapshot(&engine),
        before,
        "undo puts the part and both back"
    );
    engine.redo().unwrap();
    assert!(close(dimension(&engine, 0x51).start, p(15.0, 12.0)));
}

#[test]
fn a_free_pad_moved_takes_its_dimension_with_it() {
    let mut engine = engine();
    let rim = circle_dimension(
        engine.board(),
        DimensionKind::Diameter,
        0x52,
        p(51.05, 10.0),
    );
    place(&mut engine, &rim);
    let mut pad = engine.board().free.pads[0].clone();
    pad.position = p(50.0, 20.0);
    pad.size = p(3.0, 3.0);
    engine
        .execute(BoardCommand::ReplaceItems {
            items: vec![BoardItem::FreePad(pad)],
        })
        .unwrap();
    let followed = dimension(&engine, 0x52);
    assert!(close(followed.start, p(50.0, 20.0)), "{:?}", followed.start);
    assert_eq!(followed.value_text(), "⌀3.00mm");
}

#[test]
fn a_turned_bottom_side_pad_is_measured_where_it_sits_and_followed_as_it_turns_and_flips() {
    let mut engine = engine();
    let centre = pad_centre(engine.board(), U2, TURNED);
    assert!(
        !close(centre, p(32.0, 10.0)),
        "the turn and the mirror place it"
    );
    let at = p(centre.x + 0.9, centre.y);
    let rim = circle_dimension(engine.board(), DimensionKind::Diameter, 0x53, at);
    assert_eq!(rim.measures, Some(TURNED));
    assert!(close(rim.start, centre), "{:?} vs {centre:?}", rim.start);
    let at = p(centre.x, centre.y + 0.45);
    let hole = circle_dimension(engine.board(), DimensionKind::Radial, 0x54, at);
    assert!(close(hole.start, centre));
    assert_eq!(hole.value_text(), "R0.40mm");
    place(&mut engine, &rim);
    place(&mut engine, &hole);

    // `Rotate` sets the footprint's rotation (it is not a turn by): a
    // further quarter turn from 90 is 180.
    engine
        .execute(BoardCommand::Rotate {
            footprint: U2,
            degrees: 180.0,
        })
        .unwrap();
    let turned = pad_centre(engine.board(), U2, TURNED);
    assert!(!close(turned, centre), "the pad moved with the turn");
    // Mirrored to (-2, 0), then turned half way round: (2, 0) from (30, 10).
    assert!(close(turned, p(32.0, 10.0)), "{turned:?}");
    assert!(close(dimension(&engine, 0x53).start, turned));
    assert!(close(dimension(&engine, 0x54).start, turned));

    engine
        .execute(BoardCommand::Flip { footprint: U2 })
        .unwrap();
    let flipped = pad_centre(engine.board(), U2, TURNED);
    assert!(!close(flipped, turned), "the pad moved with the flip");
    // `flip_footprint` puts U2 on the top and its rotation to
    // (-180).rem_euclid(360) = 180. `Placement::to_world` on the top does
    // not mirror: local (2, 0) turned half way round is (-2, 0), and from
    // (30, 10) that is (28, 10).
    assert!(close(flipped, p(28.0, 10.0)), "{flipped:?}");
    assert!(close(dimension(&engine, 0x53).start, flipped));
    assert_eq!(dimension(&engine, 0x53).value_text(), "⌀1.60mm");
    assert!(close(dimension(&engine, 0x54).start, flipped));
}

#[test]
fn a_locked_dimension_on_a_pad_stays_where_it_is() {
    let mut engine = engine();
    let mut rim = circle_dimension(engine.board(), DimensionKind::Diameter, 0x55, p(10.9, 10.0));
    let mut hole = circle_dimension(engine.board(), DimensionKind::Radial, 0x56, p(10.45, 10.0));
    rim.locked = true;
    hole.locked = true;
    place(&mut engine, &rim);
    place(&mut engine, &hole);
    engine
        .execute(BoardCommand::MoveFootprint {
            footprint: U1,
            to: p(15.0, 12.0),
        })
        .unwrap();
    assert_eq!(dimension(&engine, 0x55), rim, "the rim's stays");
    assert_eq!(dimension(&engine, 0x56), hole, "the drill's stays");
}

#[test]
fn a_saved_and_reloaded_board_keeps_the_link_to_the_rim_and_the_drill() {
    let mut engine = engine();
    let rim = circle_dimension(engine.board(), DimensionKind::Diameter, 0x57, p(10.9, 10.0));
    let hole = circle_dimension(engine.board(), DimensionKind::Radial, 0x58, p(10.45, 10.0));
    place(&mut engine, &rim);
    place(&mut engine, &hole);
    let text = SnxPcb::new(engine.board().clone()).write_string().unwrap();
    let read = SnxPcb::parse(&text).unwrap().board;
    for placed in [&rim, &hole] {
        let back = read
            .free
            .dimensions
            .iter()
            .find(|d| d.uuid == placed.uuid)
            .unwrap();
        assert_eq!(back.measures, placed.measures);
    }
    // The reloaded board's dimensions still follow the pad.
    let mut engine = BoardEngine::new(read, 1);
    engine
        .execute(BoardCommand::MoveFootprint {
            footprint: U1,
            to: p(20.0, 10.0),
        })
        .unwrap();
    assert!(close(dimension(&engine, 0x57).start, p(20.0, 10.0)));
    let hole = dimension(&engine, 0x58);
    assert!(close(hole.start, p(20.0, 10.0)) && close(hole.end, p(20.4, 10.0)));
}
