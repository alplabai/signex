//! #3499: Remove Unused Pad Shapes takes the rings of vias and through-hole
//! pads off the inner layers of a four-layer board where nothing of their
//! net connects, in one undo step; Restore puts them back; and a later
//! connection on a removed layer brings that ring back in its own step.

use serde_json::json;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_pad_rings::RemovedRingsFault;
use uuid::Uuid;

use super::*;
use crate::pcb::primitive_edit::{RingItem, RingSet};
use crate::pcb::{BoardCommandError, BoardEngine, BoardItem};

const INNER_1: &str = "Inner1Copper";
const INNER_2: &str = "Inner2Copper";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn track(n: u128, a: (f64, f64), b: (f64, f64), layer: &str, net: u32) -> serde_json::Value {
    json!({"uuid": id(n), "start": {"x": a.0, "y": a.1}, "end": {"x": b.0, "y": b.1},
           "width": 0.25, "layer": layer, "net": net})
}

fn via(n: u128, x: f64, net: u32, locked: bool) -> serde_json::Value {
    json!({"uuid": id(n), "position": {"x": x, "y": 0.0}, "diameter": 0.6, "drill": 0.3,
           "layers": ["TopCopper", "BottomCopper"], "net": net, "locked": locked})
}

/// Four copper layers. Via 20 (SIG) has tracks on the top and bottom only;
/// via 30 (SIG) a track on Inner 1; via 40 (GND) sits under the outline of
/// an unfilled GND pour on Inner 2; part 50 has a through-hole PWR pad that
/// nothing touches; via 70 (SIG) is locked.
fn board() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    serde_json::from_value(json!({
        "uuid": id(1000),
        "layers": [layer(0, "TopCopper"), layer(1, INNER_1), layer(2, INNER_2),
                   layer(31, "BottomCopper")],
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "SIG"},
                 {"number": 3, "name": "PWR"}],
        "vias": [via(20, 0.0, 2, false), via(30, 20.0, 2, false), via(40, 40.0, 1, false),
                 via(70, 80.0, 2, true)],
        "segments": [track(21, (0.0, 0.0), (5.0, 0.0), "TopCopper", 2),
                     track(22, (0.0, 0.0), (-5.0, 0.0), "BottomCopper", 2),
                     track(31, (20.0, 0.0), (25.0, 0.0), INNER_1, 2)],
        "zones": [{"uuid": id(41), "net": 1, "net_name": "GND", "layer": INNER_2,
                   "outline": [{"x": 35.0, "y": -5.0}, {"x": 45.0, "y": -5.0},
                               {"x": 45.0, "y": 5.0}, {"x": 35.0, "y": 5.0}],
                   "fill_type": "pour", "unfilled": true}],
        "footprints": [{"uuid": id(50), "reference": "J1", "position": {"x": 60.0, "y": 0.0},
                        "layer": "TopCopper",
                        "pads": [{"uuid": id(51), "number": "1", "pad_type": "thru",
                                  "shape": "circle", "position": {"x": 0.0, "y": 0.0},
                                  "size": {"x": 1.6, "y": 1.6}, "drill": {"diameter": 0.8},
                                  "layers": ["TopCopper", "BottomCopper"],
                                  "net": {"number": 3, "name": "PWR"}}]}]
    }))
    .expect("a board")
}

fn json_of(board: &PcbBoard) -> serde_json::Value {
    serde_json::to_value(board).expect("a board serialises")
}

fn rings(tokens: &[&str]) -> Vec<String> {
    tokens.iter().map(|t| t.to_string()).collect()
}

fn via_rings(board: &PcbBoard, n: u128) -> Vec<String> {
    let via = board
        .vias
        .iter()
        .find(|v| v.uuid == id(n))
        .expect("the via");
    via.removed_rings.clone()
}

fn pad_rings(board: &PcbBoard) -> Vec<String> {
    board.footprints[0].pads[0].removed_rings.clone()
}

fn everything() -> PadShapeScope {
    PadShapeScope::default()
}

/// The board after Remove Unused Pad Shapes on every item, inner layers.
fn removed() -> BoardEngine {
    let mut engine = BoardEngine::new(board(), 1);
    let edit = remove_unused_pad_shapes(engine.board(), &everything(), false).expect("removes");
    engine.execute_batch(edit.commands).expect("applies");
    engine
}

#[test]
fn removal_leaves_the_inner_layers_bare_where_nothing_connects() {
    let engine = removed();
    let after = engine.board();
    assert_eq!(
        via_rings(after, 20),
        rings(&[INNER_1, INNER_2]),
        "no inner use"
    );
    assert_eq!(
        via_rings(after, 30),
        rings(&[INNER_2]),
        "its track keeps Inner 1"
    );
    assert_eq!(
        via_rings(after, 40),
        rings(&[INNER_1]),
        "an unfilled pour's outline keeps Inner 2"
    );
    assert_eq!(pad_rings(after), rings(&[INNER_1, INNER_2]));
    assert!(via_rings(after, 70).is_empty(), "a locked via is left");
    let kept = pcb_geom::via_pieces(&after.vias[0]).expect("pieces");
    let inner = 1
        << pcb_geom::layer_bit(signex_types::pcb_layer::CopperLayer::Inner(
            signex_types::pcb_layer::InnerCopper::new(1).expect("inner 1"),
        ));
    let on_inner: Vec<_> = pcb_geom::pieces_on(kept, inner).collect();
    assert_eq!(
        on_inner,
        vec![pcb_geom::Shape::Disc {
            center: pcb_geom::PointNm::new(0, 0),
            radius: 150_000,
        }],
        "only the 0.3 mm barrel is left on Inner 1"
    );
}

#[test]
fn the_report_and_the_preview_count_each_layer_by_vias_and_pads() {
    let board = board();
    let edit = remove_unused_pad_shapes(&board, &everything(), false).expect("removes");
    let expected = vec![
        PadShapeCount {
            layer: INNER_1.into(),
            vias: 2,
            pads: 1,
        },
        PadShapeCount {
            layer: INNER_2.into(),
            vias: 2,
            pads: 1,
        },
    ];
    assert_eq!(edit.report.pad_shapes, expected);
    assert_eq!(edit.report.locked, 1, "the locked via");
    assert_eq!(edit.report.unreadable, 0);
    assert_eq!(edit.report.skipped, 0, "locked items have their own count");
    assert_eq!(edit.report.changed.len(), 4);
    assert_eq!(
        unused_pad_shapes_preview(&board, &everything(), false),
        expected
    );
}

#[test]
fn one_undo_puts_every_ring_back() {
    let mut engine = BoardEngine::new(board(), 1);
    let before = json_of(engine.board());
    let edit = remove_unused_pad_shapes(engine.board(), &everything(), false).expect("removes");
    engine.execute_batch(edit.commands).expect("applies");
    assert_ne!(json_of(engine.board()), before);
    assert_eq!(engine.undo_len(), 1, "one undo step");
    engine.undo().expect("undoes");
    assert_eq!(json_of(engine.board()), before, "undo restores the board");
}

#[test]
fn the_outer_layers_go_only_on_vias_and_only_when_asked() {
    let board = board();
    let edit = remove_unused_pad_shapes(&board, &everything(), true).expect("removes");
    let mut engine = BoardEngine::new(board, 1);
    engine.execute_batch(edit.commands).expect("applies");
    let after = engine.board();
    assert_eq!(
        via_rings(after, 40),
        rings(&["TopCopper", INNER_1, "BottomCopper"])
    );
    assert_eq!(
        via_rings(after, 20),
        rings(&[INNER_1, INNER_2]),
        "tracks on both sides"
    );
    assert_eq!(
        pad_rings(after),
        rings(&[INNER_1, INNER_2]),
        "a pad keeps its outer rings"
    );
}

#[test]
fn the_scope_narrows_to_kinds_nets_and_items() {
    let board = board();
    let vias = PadShapeScope {
        kinds: PadShapeKinds::Vias,
        ..everything()
    };
    let edit = remove_unused_pad_shapes(&board, &vias, false).expect("removes");
    assert!(edit.report.pad_shapes.iter().all(|c| c.pads == 0));
    let power = PadShapeScope {
        nets: Some([3].into()),
        ..everything()
    };
    let edit = remove_unused_pad_shapes(&board, &power, false).expect("removes");
    assert_eq!(edit.report.changed, vec![id(51)]);
    let by_footprint = PadShapeScope {
        ids: Some([id(50)].into()),
        ..everything()
    };
    let edit = remove_unused_pad_shapes(&board, &by_footprint, false).expect("removes");
    assert_eq!(edit.report.changed, vec![id(51)]);
    let locked_only = PadShapeScope {
        ids: Some([id(70)].into()),
        ..everything()
    };
    assert_eq!(
        remove_unused_pad_shapes(&board, &locked_only, false),
        Err(ToolRefusal::NoUnusedPadShapes)
    );
}

#[test]
fn restore_puts_the_rings_back_all_or_by_layer() {
    let mut engine = removed();
    let inner_2 = [signex_types::pcb_layer::CopperLayer::Inner(
        signex_types::pcb_layer::InnerCopper::new(2).expect("inner 2"),
    )];
    let edit = restore_pad_shapes(engine.board(), &everything(), Some(&inner_2)).expect("restores");
    engine.execute_batch(edit.commands).expect("applies");
    assert_eq!(via_rings(engine.board(), 20), rings(&[INNER_1]));
    assert!(via_rings(engine.board(), 30).is_empty());
    let edit = restore_pad_shapes(engine.board(), &everything(), None).expect("restores");
    engine.execute_batch(edit.commands).expect("applies");
    assert!(
        engine
            .board()
            .vias
            .iter()
            .all(|v| v.removed_rings.is_empty())
    );
    assert!(pad_rings(engine.board()).is_empty());
    assert_eq!(
        restore_pad_shapes(engine.board(), &everything(), None),
        Err(ToolRefusal::NoRemovedPadShapes)
    );
}

fn add_track(engine: &mut BoardEngine, track: serde_json::Value) {
    let segment = serde_json::from_value(track).expect("a track");
    let add = BoardCommand::AddItems {
        items: vec![BoardItem::Segment(segment)],
    };
    engine.execute_batch(vec![add]).expect("adds");
}

#[test]
fn a_new_inner_track_on_the_barrel_brings_its_ring_back_in_the_same_step() {
    let mut engine = removed();
    let steps = engine.undo_len();
    add_track(&mut engine, track(90, (0.0, 0.0), (0.0, -5.0), INNER_2, 2));
    assert_eq!(
        via_rings(engine.board(), 20),
        rings(&[INNER_1]),
        "Inner 2 is back"
    );
    assert_eq!(engine.undo_len(), steps + 1, "one step");
    engine.undo().expect("undoes");
    assert!(engine.board().segments.iter().all(|s| s.uuid != id(90)));
    assert_eq!(
        via_rings(engine.board(), 20),
        rings(&[INNER_1, INNER_2]),
        "undo takes the track and the ring back together"
    );
}

#[test]
fn a_pass_by_or_another_net_brings_no_ring_back() {
    let mut engine = removed();
    add_track(&mut engine, track(91, (-5.0, 1.0), (5.0, 1.0), INNER_1, 2));
    add_track(&mut engine, track(92, (-5.0, 0.0), (5.0, 0.0), INNER_2, 1));
    assert_eq!(via_rings(engine.board(), 20), rings(&[INNER_1, INNER_2]));
}

#[test]
fn the_command_refuses_a_list_the_file_could_not_store() {
    let mut engine = BoardEngine::new(board(), 1);
    let on_via = |tokens: &[&str]| BoardCommand::SetRemovedRings {
        rings: vec![RingSet {
            item: RingItem::Via(id(20)),
            rings: rings(tokens),
        }],
    };
    let refused = |fault| Err(BoardCommandError::RemovedRings(fault));
    assert_eq!(
        engine.execute(on_via(&["Inner5Copper"])),
        refused(RemovedRingsFault::OutsideSpan("Inner5Copper".into())),
        "not a layer of the board"
    );
    assert_eq!(
        engine.execute(on_via(&[INNER_1, INNER_1])),
        refused(RemovedRingsFault::Repeated(INNER_1.into()))
    );
    assert_eq!(engine.undo_len(), 0, "nothing applied");
}

/// Via 30 made blind, Top to Inner 1, holding Inner 1 and a stale Inner 2.
fn with_stale_token() -> PcbBoard {
    let mut b = board();
    let via = b
        .vias
        .iter_mut()
        .find(|v| v.uuid == id(30))
        .expect("via 30");
    via.via_type = signex_types::pcb::ViaType::Blind;
    via.layers = rings(&["TopCopper", INNER_1]);
    via.removed_rings = rings(&[INNER_1, INNER_2]);
    b
}

#[test]
fn restore_leaves_a_stale_token_uncounted_and_its_undo_replays_exactly() {
    let mut engine = BoardEngine::new(with_stale_token(), 1);
    let scope = PadShapeScope {
        ids: Some([id(30)].into()),
        ..everything()
    };
    let edit = restore_pad_shapes(engine.board(), &scope, None).expect("restores");
    assert_eq!(
        edit.report.pad_shapes,
        vec![PadShapeCount {
            layer: INNER_1.into(),
            vias: 1,
            pads: 0,
        }],
        "the stale token is not counted"
    );
    engine.execute_batch(edit.commands).expect("applies");
    assert_eq!(
        via_rings(engine.board(), 30),
        rings(&[INNER_2]),
        "stale kept"
    );
    engine.undo().expect("the undo replays");
    assert_eq!(via_rings(engine.board(), 30), rings(&[INNER_1, INNER_2]));
    engine.redo().expect("the redo replays");
    assert_eq!(via_rings(engine.board(), 30), rings(&[INNER_2]));
    let stale_only = PadShapeScope {
        ids: Some([id(30)].into()),
        ..everything()
    };
    assert_eq!(
        restore_pad_shapes(engine.board(), &stale_only, None),
        Err(ToolRefusal::NoRemovedPadShapes),
        "a stale token alone is nothing to restore"
    );
}

#[test]
fn an_undo_of_set_removed_rings_replays_a_stale_token() {
    let mut engine = BoardEngine::new(with_stale_token(), 1);
    let set = BoardCommand::SetRemovedRings {
        rings: vec![RingSet {
            item: RingItem::Via(id(30)),
            rings: Vec::new(),
        }],
    };
    engine.execute(set).expect("clears the list");
    engine.undo().expect("puts back a token outside the span");
    assert_eq!(via_rings(engine.board(), 30), rings(&[INNER_1, INNER_2]));
}

/// A GND track touching via 40's barrel on Inner 1 brings that ring back;
/// the SIG via 20 is left as it was.
#[test]
fn the_live_restore_reads_the_net_that_changed_and_leaves_the_others() {
    let mut engine = removed();
    add_track(&mut engine, track(93, (40.0, 0.0), (40.0, 4.0), INNER_1, 1));
    assert!(
        via_rings(engine.board(), 40).is_empty(),
        "GND's ring is back"
    );
    assert_eq!(via_rings(engine.board(), 20), rings(&[INNER_1, INNER_2]));
    add_track(
        &mut engine,
        track(94, (60.0, 10.0), (70.0, 10.0), INNER_2, 3),
    );
    assert_eq!(
        via_rings(engine.board(), 20),
        rings(&[INNER_1, INNER_2]),
        "an edit of another net far away"
    );
}

#[test]
fn the_live_restore_acts_on_a_locked_via() {
    let mut engine = BoardEngine::new(board(), 1);
    let set = BoardCommand::SetRemovedRings {
        rings: vec![RingSet {
            item: RingItem::Via(id(70)),
            rings: rings(&[INNER_1]),
        }],
    };
    engine
        .execute(set)
        .expect("the command does not read locks");
    assert_eq!(via_rings(engine.board(), 70), rings(&[INNER_1]));
    add_track(&mut engine, track(95, (80.0, 0.0), (85.0, 0.0), INNER_1, 2));
    assert!(
        via_rings(engine.board(), 70).is_empty(),
        "it only adds copper"
    );
}

#[test]
fn adding_or_replacing_an_item_refuses_a_list_the_file_could_not_store() {
    let mut engine = BoardEngine::new(board(), 1);
    let mut bad = engine.board().vias[0].clone();
    bad.removed_rings = rings(&["Silk"]);
    assert_eq!(
        engine.execute(BoardCommand::ReplaceItems {
            items: vec![BoardItem::Via(bad.clone())],
        }),
        Err(BoardCommandError::RemovedRings(
            RemovedRingsFault::NotCopper("Silk".into())
        ))
    );
    bad.uuid = id(99);
    bad.removed_rings = rings(&[INNER_1, INNER_1]);
    assert_eq!(
        engine.execute(BoardCommand::AddItems {
            items: vec![BoardItem::Via(bad)],
        }),
        Err(BoardCommandError::RemovedRings(
            RemovedRingsFault::Repeated(INNER_1.into())
        ))
    );
    assert_eq!(engine.undo_len(), 0);
}

/// Part 50 with through-hole pads 1 and 2, 5 mm apart (pads of no net that
/// overlapped would be one copper, and the live restore would rightly put
/// the ring back), each with Inner 1 removed.
fn part_with_rings() -> PcbBoard {
    let mut b = board();
    let fp = &mut b.footprints[0];
    let mut second = fp.pads[0].clone();
    second.uuid = id(52);
    second.number = "2".into();
    second.position = signex_types::pcb::Point::new(5.0, 0.0);
    second.net = None;
    fp.pads[0].net = None;
    fp.pads.push(second);
    for pad in &mut fp.pads {
        pad.removed_rings = rings(&[INNER_1]);
    }
    b
}

/// The template of an update: pads 1 and 3, fresh uuids, top side.
fn update_template(board: &PcbBoard) -> signex_types::pcb::Footprint {
    let mut template = board.footprints[0].clone();
    template.uuid = id(200);
    template.position = signex_types::pcb::Point::new(0.0, 0.0);
    for (pad, (n, number)) in template.pads.iter_mut().zip([(201, "1"), (202, "3")]) {
        pad.uuid = id(n);
        pad.number = number.into();
        pad.removed_rings.clear();
    }
    template
}

#[test]
fn a_footprint_update_carries_rings_by_pad_number_and_drops_a_lost_number() {
    let board = part_with_rings();
    let template = update_template(&board);
    let mut engine = BoardEngine::new(board, 1);
    engine
        .execute(BoardCommand::ReplaceFootprint {
            footprint: id(50),
            with: Box::new(template),
        })
        .expect("replaces");
    let pads = &engine.board().footprints[0].pads;
    let by_number = |n: &str| pads.iter().find(|p| p.number == n);
    assert_eq!(
        by_number("1").expect("pad 1").removed_rings,
        rings(&[INNER_1])
    );
    assert!(by_number("3").expect("pad 3").removed_rings.is_empty());
    assert!(by_number("2").is_none(), "number 2 is gone, and its list");
}

#[test]
fn a_new_placement_starts_with_every_ring() {
    let board = part_with_rings();
    let mut template = update_template(&board);
    for pad in &mut template.pads {
        pad.removed_rings = rings(&[INNER_1]);
    }
    let part = crate::pcb::part_place::PartToPlace::new(template, "J", "").expect("a part");
    let placed = part.footprint_at(
        id(300),
        signex_types::pcb::Point::new(5.0, 5.0),
        "J2",
        &Default::default(),
    );
    assert!(placed.pads.iter().all(|p| p.removed_rings.is_empty()));
}

/// A SIG track on a layer that is not copper makes SIG's copper unreadable:
/// vias 20 and 30 are counted as such, apart from the locked via 70.
#[test]
fn locked_and_unreadable_items_are_counted_apart() {
    let mut b = board();
    let silk: signex_types::pcb::Segment =
        serde_json::from_value(track(96, (0.0, 10.0), (5.0, 10.0), "TopSilkscreen", 2))
            .expect("a track");
    b.segments.push(silk);
    let edit = remove_unused_pad_shapes(&b, &everything(), false).expect("removes");
    assert_eq!((edit.report.locked, edit.report.unreadable), (1, 2));
    assert_eq!(edit.report.skipped, 0);
    assert!(
        !edit.report.changed.contains(&id(20)) && !edit.report.changed.contains(&id(30)),
        "nothing planned for SIG"
    );
}

/// A pad loses inner rings only (#3499, N4); a via may lose its outer ones.
#[test]
fn a_pad_refuses_a_new_outer_token_and_a_via_takes_one() {
    let mut engine = BoardEngine::new(board(), 1);
    let on = |item, tokens: &[&str]| BoardCommand::SetRemovedRings {
        rings: vec![RingSet {
            item,
            rings: rings(tokens),
        }],
    };
    let pad = RingItem::Pad {
        footprint: id(50),
        pad: id(51),
    };
    assert_eq!(
        engine.execute(on(pad, &["TopCopper"])),
        Err(BoardCommandError::RemovedRings(
            RemovedRingsFault::OuterOnPad("TopCopper".into())
        ))
    );
    let mut part = engine.board().footprints[0].clone();
    part.pads[0].removed_rings = rings(&["BottomCopper"]);
    let replace = BoardCommand::ReplacePads {
        pads: vec![crate::pcb::FootprintPad {
            footprint: id(50),
            pad: part.pads[0].clone(),
        }],
    };
    assert_eq!(
        engine.execute(replace),
        Err(BoardCommandError::RemovedRings(
            RemovedRingsFault::OuterOnPad("BottomCopper".into())
        ))
    );
    engine
        .execute(on(RingItem::Via(id(20)), &["TopCopper"]))
        .expect("a via may lose its outer ring");
}

/// A pad's outer token from a file is stale: kept, with no effect.
#[test]
fn a_pads_outer_token_from_a_file_is_stale() {
    let mut b = board();
    b.footprints[0].pads[0].removed_rings = rings(&["TopCopper", INNER_1]);
    let pad = &b.footprints[0].pads[0];
    assert_eq!(
        pad.effective_rings(),
        vec![signex_types::pcb_layer::CopperLayer::Inner(
            signex_types::pcb_layer::InnerCopper::new(1).expect("inner 1")
        )]
    );
    let scope = PadShapeScope {
        ids: Some([id(51)].into()),
        ..everything()
    };
    let mut engine = BoardEngine::new(b, 1);
    let edit = restore_pad_shapes(engine.board(), &scope, None).expect("restores");
    engine.execute_batch(edit.commands).expect("applies");
    assert_eq!(pad_rings(engine.board()), rings(&["TopCopper"]), "kept");
}

/// S2: a dimension of a kind this build does not know cannot be added; a
/// paste leaves it out and says how many.
#[test]
fn an_unknown_kind_dimension_is_refused_and_a_paste_leaves_it_out() {
    let mut engine = BoardEngine::new(board(), 1);
    let mut dimension = signex_types::pcb_dimension::BoardDimension::new(
        id(97),
        signex_types::pcb::Point::new(0.0, 20.0),
        signex_types::pcb::Point::new(10.0, 20.0),
        2.0,
    );
    dimension.unknown_kind = Some("spiral".into());
    assert_eq!(
        engine.execute(BoardCommand::AddItems {
            items: vec![BoardItem::Dimension(dimension.clone())],
        }),
        Err(BoardCommandError::UnknownDimensionKind {
            dimension: id(97),
            kind: "spiral".into(),
        })
    );
    let mut source = board();
    source.free.dimensions.push(dimension);
    let copy = crate::pcb::BoardClipboard::copy(
        &source,
        &[
            crate::pcb::BoardItemId::Dimension(id(97)),
            crate::pcb::BoardItemId::Segment(id(21)),
        ],
        1.0,
    )
    .expect("copies")
    .expect("items are carried");
    assert_eq!(copy.unknown_kind_dimensions(), 1);
    let mut next = 500u128;
    let mut new_id = || {
        next += 1;
        id(next)
    };
    let at = signex_types::pcb::Point::new(30.0, 30.0);
    let (command, _) = copy
        .paste_command(engine.board(), at, &mut new_id, &mut |_| None)
        .expect("pastes");
    let BoardCommand::AddItems { items } = &command else {
        panic!("a paste adds items");
    };
    assert!(!items.iter().any(|i| matches!(i, BoardItem::Dimension(_))));
    engine.execute(command).expect("the rest pastes");
}
