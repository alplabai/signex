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
    assert_eq!(edit.report.skipped, 1, "the locked via");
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
