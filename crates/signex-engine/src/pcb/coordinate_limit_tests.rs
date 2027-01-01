//! #4227: an edit that leaves a stored point past the board coordinate
//! limit is refused with nothing changed and no undo step; what was outside
//! before may stay, be edited in place, be deleted or be brought back
//! inside; undo, redo and a batch that only puts a whole board back are
//! never refused. Every stored point counts, each kind below once.

use serde_json::json;
use signex_types::pcb::{PcbBoard, Point, Room, RoomOutline};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_sketch::{BoardSketch, PcbCutout, PcbHole, PcbKeepout};
use signex_types::sketch::attr::KeepoutKinds;
use uuid::Uuid;

use super::coordinate_limit::{LimitedPart, PartLabel, PartNoun, outside_limit};
use super::tests::{FP_A, FP_B, SEG_1, TEXT_1, VIA_1, ZONE_1, board, id, snapshot};
use super::{BoardCommand, BoardCommandError, BoardEngine, BoardItem, BoardItemId};

const LIMIT: f64 = 1000.0;
const FAR: f64 = 2.0 * LIMIT;

fn limited(board: PcbBoard) -> BoardEngine {
    let mut engine = BoardEngine::new(board, 1);
    engine.set_coordinate_limit(Some(LIMIT));
    engine
}

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn move_to(footprint: &str, x: f64) -> BoardCommand {
    BoardCommand::MoveFootprint {
        footprint: id(footprint),
        to: p(x, 0.0),
    }
}

fn move_fp_a(x: f64) -> BoardCommand {
    move_to(FP_A, x)
}

/// Track SEG_1 with its end at `x`.
fn seg_1_ending_at(board: &PcbBoard, x: f64) -> BoardCommand {
    let mut segment = (board.segments.iter())
        .find(|segment| segment.uuid == id(SEG_1))
        .cloned()
        .expect("SEG_1");
    segment.end = p(x, 0.0);
    BoardCommand::ReplaceItems {
        items: vec![BoardItem::Segment(segment)],
    }
}

/// The board with SEG_1 ending at `x`, as a file can hold it.
fn board_with_seg_1_at(x: f64) -> PcbBoard {
    let mut board = board();
    let segment = (board.segments.iter_mut())
        .find(|segment| segment.uuid == id(SEG_1))
        .expect("SEG_1");
    segment.end = p(x, 0.0);
    board
}

/// The part a refused edit names.
fn refused_part(refused: &BoardCommandError) -> LimitedPart {
    match refused {
        BoardCommandError::OutsideCoordinateLimit { part, .. } => *part,
        other => panic!("not a limit refusal: {other}"),
    }
}

fn outside_parts(board: &PcbBoard) -> Vec<LimitedPart> {
    outside_limit(board, LIMIT).into_keys().collect()
}

#[test]
fn a_move_past_the_limit_is_refused_with_nothing_changed_and_no_step() {
    let mut engine = limited(board());
    let before = snapshot(engine.board());
    let revision = engine.revision();
    let refused = engine.execute(move_fp_a(LIMIT + 0.001)).unwrap_err();
    assert_eq!(
        refused,
        BoardCommandError::OutsideCoordinateLimit {
            part: LimitedPart::Item(BoardItemId::Footprint(id(FP_A))),
            label: PartLabel {
                noun: PartNoun::Footprint,
                name: Some("U1".into()),
            },
            limit_mm: LIMIT,
        }
    );
    let said = refused.to_string();
    assert!(said.starts_with("footprint U1 would end outside"), "{said}");
    assert!(said.contains("1000 mm"), "{said}");
    assert_eq!(snapshot(engine.board()), before);
    assert_eq!(engine.revision(), revision);
    assert!(!engine.can_undo());
    let on_the_limit = seg_1_ending_at(engine.board(), LIMIT);
    engine
        .execute(on_the_limit)
        .expect("on the limit is inside");
}

#[test]
fn an_engine_with_no_limit_checks_nothing() {
    let mut engine = BoardEngine::new(board(), 1);
    engine.execute(move_fp_a(LIMIT * 10.0)).expect("no limit");
}

/// An item outside from the file is kept whole: it may stay, be edited in
/// place (another item's edit) or come back inside, but not move to
/// another place outside.
#[test]
fn an_item_outside_from_the_file_may_stay_be_edited_in_place_or_come_back() {
    let start = board_with_seg_1_at(FAR);
    let part = LimitedPart::Item(BoardItemId::Segment(id(SEG_1)));
    assert!(outside_limit(&start, LIMIT).contains_key(&part), "control");
    let mut engine = limited(start);

    engine.execute(move_fp_a(5.0)).expect("another edit");
    let further = seg_1_ending_at(engine.board(), LIMIT * 3.0);
    let refused = engine.execute(further).unwrap_err();
    assert_eq!(refused_part(&refused), part);
    let said = refused.to_string();
    assert!(said.starts_with("track 00000000 would end"), "{said}");
    let inside = seg_1_ending_at(engine.board(), 2.0);
    engine.execute(inside).expect("back inside");
    assert!(outside_limit(engine.board(), LIMIT).is_empty());
    assert!(engine.undo().unwrap().is_some());
    assert!(outside_limit(engine.board(), LIMIT).contains_key(&part));
    assert!(engine.redo().unwrap().is_some());
}

/// #4536 review point 4: a 1200 mm board outline read from a file can be
/// brought back inside one corner at a time. Pulling one right-hand corner
/// in to 900 mm is allowed while the other is still outside, and so is
/// moving a corner inside; only a point newly outside is refused.
#[test]
fn a_too_large_outline_can_be_brought_back_one_corner_at_a_time() {
    let outline = |right_bottom: f64, right_top: f64, left: f64| {
        let outline = vec![
            p(left, 0.0),
            p(right_bottom, 0.0),
            p(right_top, 50.0),
            p(0.0, 50.0),
        ];
        BoardCommand::SetBoardOutline { outline }
    };
    let mut start = board();
    start.outline = vec![p(0.0, 0.0), p(1200.0, 0.0), p(1200.0, 50.0), p(0.0, 50.0)];
    let mut engine = limited(start);

    engine
        .execute(outline(900.0, 1200.0, 0.0))
        .expect("one corner pulled in, the other still outside");
    engine
        .execute(outline(900.0, 1200.0, 10.0))
        .expect("a corner inside moved");
    let further = engine.execute(outline(900.0, 1300.0, 10.0)).unwrap_err();
    assert_eq!(refused_part(&further), LimitedPart::Outline);
    assert_eq!(
        outside_limit(engine.board(), LIMIT)[&LimitedPart::Outline],
        [p(10.0, 0.0), p(900.0, 0.0), p(1200.0, 50.0), p(0.0, 50.0)],
        "the refused edit changed nothing"
    );
    engine
        .execute(outline(900.0, 900.0, 10.0))
        .expect("the last corner pulled in");
    assert!(outside_limit(engine.board(), LIMIT).is_empty());
}

#[test]
fn deleting_an_item_outside_the_limit_is_not_refused() {
    let mut engine = limited(board_with_seg_1_at(-FAR));
    let delete = BoardCommand::DeleteItems {
        items: vec![BoardItemId::Segment(id(SEG_1))],
    };
    engine.execute(delete).expect("a delete");
    assert!(outside_limit(engine.board(), LIMIT).is_empty());
}

/// A batch that is only a whole board put back is not held to the limit;
/// one with another command beside it is.
#[test]
fn only_a_whole_board_put_back_alone_is_not_held_to_the_limit() {
    let whole = || BoardCommand::ReplaceBoard {
        board: Box::new(board_with_seg_1_at(FAR)),
    };
    let mut engine = limited(board());
    engine.execute(whole()).expect("a revision put back");

    let mut engine = limited(board());
    let before = snapshot(engine.board());
    let refused = engine
        .execute_batch(vec![whole(), move_fp_a(5.0)])
        .unwrap_err();
    assert_eq!(
        refused_part(&refused),
        LimitedPart::Item(BoardItemId::Segment(id(SEG_1)))
    );
    assert_eq!(snapshot(engine.board()), before);
}

/// FP_A's silkscreen line ends 2.5 mm right of it in its own frame, about
/// 1.54 mm right once turned by its 33.3 degrees: with the part 0.5 mm
/// inside the limit, the line's end is past it.
#[test]
fn a_footprint_drawing_placed_past_the_limit_counts() {
    let mut engine = limited(board());
    let refused = engine.execute(move_fp_a(LIMIT - 0.5)).unwrap_err();
    assert_eq!(
        refused_part(&refused),
        LimitedPart::Item(BoardItemId::Footprint(id(FP_A)))
    );
    engine
        .execute(move_fp_a(LIMIT - 2.0))
        .expect("all of it inside");
}

/// FP_A's designator sits at (0.7, -2.0) in its frame, about 1.68 mm right
/// once turned; its drawing reaches 1.54 mm and its pads less. At 1.6 mm
/// inside the limit only the designator is past it.
#[test]
fn a_designator_position_counts() {
    let mut engine = limited(board());
    let refused = engine.execute(move_fp_a(LIMIT - 1.6)).unwrap_err();
    assert_eq!(
        refused_part(&refused),
        LimitedPart::Item(BoardItemId::Footprint(id(FP_A)))
    );
    let mut without = board();
    without.footprints[0].properties[0].position = None;
    let mut engine = limited(without);
    engine
        .execute(move_fp_a(LIMIT - 1.6))
        .expect("no designator position, all inside");
}

/// FP_B is on the bottom, so its pad 5 mm right in its own frame lands
/// 5 mm left of it: moved 4 mm inside the left limit it is refused, and
/// moved 4 mm inside the right limit it is not.
#[test]
fn a_bottom_side_footprint_counts_its_pads_mirrored() {
    let mut board = board();
    let mut pad = board.footprints[0].pads[0].clone();
    pad.position = p(5.0, 0.0);
    board.footprints[1].pads.push(pad);
    assert!(board.footprints[1].is_bottom_side(), "control");
    let mut engine = limited(board);
    let refused = engine.execute(move_to(FP_B, -(LIMIT - 4.0))).unwrap_err();
    assert_eq!(
        refused_part(&refused),
        LimitedPart::Item(BoardItemId::Footprint(id(FP_B)))
    );
    engine
        .execute(move_to(FP_B, LIMIT - 4.0))
        .expect("its pad 5 mm left, inside");
}

#[test]
fn the_origin_counts() {
    let mut options = board().options;
    options.origin.at = p(0.0, FAR);
    let mut engine = limited(board());
    let refused = engine
        .execute(BoardCommand::SetBoardOptions {
            options: Box::new(options),
        })
        .unwrap_err();
    assert_eq!(refused_part(&refused), LimitedPart::Origin);
}

/// A part's id is its item's or record's uuid; the outline and the origin,
/// one per board, have none.
#[test]
fn a_part_s_id_is_its_own_uuid() {
    let track = LimitedPart::Item(BoardItemId::Segment(id(SEG_1)));
    assert_eq!(track.id(), Some(id(SEG_1)));
    let hole = Uuid::from_u128(0x706);
    assert_eq!(LimitedPart::Hole(hole).id(), Some(hole));
    assert_eq!(LimitedPart::Outline.id(), None);
    assert_eq!(LimitedPart::Origin.id(), None);
}

/// One board per kind of stored point, with only that point past the
/// limit: the walk names exactly that part.
#[test]
fn each_kind_of_stored_point_counts() {
    let item = LimitedPart::Item;
    let far_ring = || vec![p(0.0, 0.0), p(FAR, 0.0), p(FAR, 1.0)];
    type Case<'a> = (&'a str, Box<dyn Fn(&mut PcbBoard)>, LimitedPart);
    let cases: Vec<Case> = vec![
        (
            "a footprint pad",
            Box::new(|b: &mut PcbBoard| b.footprints[0].pads[0].position = p(FAR, 0.0)),
            item(BoardItemId::Footprint(id(FP_A))),
        ),
        (
            "a footprint cutout",
            Box::new(move |b: &mut PcbBoard| {
                b.footprints[0].cutouts.push(PcbCutout {
                    uuid: Uuid::from_u128(0x701),
                    boundary: far_ring(),
                    edge_radius: 0.0,
                    through: true,
                    depth: None,
                    side: Default::default(),
                })
            }),
            item(BoardItemId::Footprint(id(FP_A))),
        ),
        (
            "a via",
            Box::new(|b: &mut PcbBoard| b.vias[0].position = p(FAR, 0.0)),
            item(BoardItemId::Via(id(VIA_1))),
        ),
        (
            "a zone corner",
            Box::new(|b: &mut PcbBoard| b.zones[0].outline[0] = p(0.0, -FAR)),
            item(BoardItemId::Zone(id(ZONE_1))),
        ),
        (
            "a zone hole corner",
            Box::new(|b: &mut PcbBoard| b.zones[0].holes = vec![vec![p(-FAR, 0.0)]]),
            item(BoardItemId::Zone(id(ZONE_1))),
        ),
        (
            "a string",
            Box::new(|b: &mut PcbBoard| b.texts[0].position = p(0.0, FAR)),
            item(BoardItemId::Text(id(TEXT_1))),
        ),
        (
            "a free arc",
            Box::new(|b: &mut PcbBoard| {
                let arc = json!({
                    "uuid": Uuid::from_u128(0x702), "start": {"x": 0.0, "y": 0.0},
                    "mid": {"x": 1.0, "y": 1.0}, "end": {"x": FAR, "y": 0.0},
                    "width": 0.25, "layer": "TopCopper", "net": 0
                });
                b.free.arcs.push(serde_json::from_value(arc).unwrap());
            }),
            item(BoardItemId::Arc(Uuid::from_u128(0x702))),
        ),
        (
            "a dimension",
            Box::new(|b: &mut PcbBoard| {
                let id = Uuid::from_u128(0x703);
                let dimension = BoardDimension::new(id, p(0.0, 0.0), p(FAR, 0.0), 1.0);
                b.free.dimensions.push(dimension);
            }),
            item(BoardItemId::Dimension(Uuid::from_u128(0x703))),
        ),
        (
            "a board drawing",
            Box::new(|b: &mut PcbBoard| {
                let drawing = json!({
                    "uuid": Uuid::from_u128(0x704), "graphic_type": "line",
                    "layer": "Mechanical2", "width": 0.1,
                    "start": {"x": 0.0, "y": 0.0}, "end": {"x": FAR, "y": 0.0}
                });
                b.graphics.push(serde_json::from_value(drawing).unwrap());
            }),
            item(BoardItemId::Graphic(Uuid::from_u128(0x704))),
        ),
        (
            "a room",
            Box::new(|b: &mut PcbBoard| {
                let outline = RoomOutline::Rect {
                    x_mm: FAR,
                    y_mm: 0.0,
                    w_mm: 1.0,
                    h_mm: 1.0,
                };
                let room = Room::drawn(Uuid::from_u128(0x705), "far".into(), "#A058C8", outline);
                b.rooms.push(room);
            }),
            LimitedPart::Room(Uuid::from_u128(0x705)),
        ),
        (
            "a sketch hole",
            Box::new(|b: &mut PcbBoard| {
                b.sketch = Some(BoardSketch {
                    holes: vec![PcbHole {
                        uuid: Uuid::from_u128(0x706),
                        position: p(FAR, FAR),
                        drill: 3.2,
                        plated: false,
                        net: None,
                        unknown_columns: Default::default(),
                    }],
                    ..Default::default()
                })
            }),
            LimitedPart::Hole(Uuid::from_u128(0x706)),
        ),
        (
            "a sketch keepout",
            Box::new(move |b: &mut PcbBoard| {
                b.sketch = Some(BoardSketch {
                    keepouts: vec![PcbKeepout {
                        uuid: Uuid::from_u128(0x707),
                        boundary: far_ring(),
                        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
                        forbids: KeepoutKinds::ALL_COPPER,
                    }],
                    ..Default::default()
                })
            }),
            LimitedPart::Keepout(Uuid::from_u128(0x707)),
        ),
    ];
    assert_eq!(outside_parts(&board()), Vec::new(), "control");
    for (what, put_far, part) in cases {
        let mut far = board();
        put_far(&mut far);
        assert_eq!(outside_parts(&far), vec![part], "{what}");
    }
}

/// A board of 100 000 tracks: the check refuses the one track moved
/// outside and lets an edit inside through. Timed elsewhere; this pins
/// only the answers.
#[test]
fn a_large_board_is_checked_correctly() {
    let mut big = board();
    let template = big.segments[0].clone();
    big.segments = (0..100_000u32)
        .map(|n| {
            let mut segment = template.clone();
            segment.uuid = Uuid::from_u128(0x10_0000 + u128::from(n));
            segment.start = p(f64::from(n % 900), 1.0);
            segment.end = p(f64::from(n % 900) + 0.5, 1.0);
            segment
        })
        .collect();
    let mut engine = limited(big);
    let mut last = engine.board().segments[99_999].clone();
    last.end = p(FAR, 1.0);
    let refused = engine
        .execute(BoardCommand::ReplaceItems {
            items: vec![BoardItem::Segment(last.clone())],
        })
        .unwrap_err();
    assert_eq!(
        refused_part(&refused),
        LimitedPart::Item(BoardItemId::Segment(last.uuid))
    );
    last.end = p(950.0, 1.0);
    engine
        .execute(BoardCommand::ReplaceItems {
            items: vec![BoardItem::Segment(last)],
        })
        .expect("inside");
    assert!(outside_limit(engine.board(), LIMIT).is_empty());
}
