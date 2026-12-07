//! #2906: copy and paste of the new dimension kinds. A pasted dimension
//! names the pasted copy of what it measures, a part, track or via
//! included, and follows it; a Duplicate replay compares every point of a
//! dimension, not only its two ends.

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use uuid::Uuid;

use super::anchors::lands_on_its_kind;
use super::*;
use crate::pcb::BoardEngine;

const VIA: Uuid = Uuid::from_u128(30);
const LEADER: Uuid = Uuid::from_u128(90);

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

fn ids_from(start: u128) -> impl FnMut() -> Uuid {
    let mut next = start;
    move || {
        next += 1;
        Uuid::from_u128(next)
    }
}

fn keep(_: &str) -> Option<String> {
    None
}

/// A leader from (20, 14.2) to (25, 18) pointing at a via at (20, 14).
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.0},
        "vias": [{"uuid": VIA, "position": {"x": 20.0, "y": 14.0}, "diameter": 0.6}]
    }))
    .unwrap();
    let mut leader = BoardDimension::new(LEADER, p(20.0, 14.2), p(25.0, 18.0), 0.0);
    leader.set_kind(DimensionKind::Leader);
    leader.measures = Some(VIA);
    board.free.dimensions.push(leader);
    board
}

fn paste(engine: &mut BoardEngine, copy: &BoardClipboard, by: Point) {
    let at = Point::new(copy.origin().x + by.x, copy.origin().y + by.y);
    let (command, _) = copy
        .paste_command(engine.board(), at, &mut ids_from(100), &mut keep)
        .expect("the paste is built");
    engine.execute(command).expect("the paste applies");
}

#[test]
fn a_leader_pasted_with_its_via_points_at_the_pasted_via_and_follows_it() {
    let source = board();
    let items = [BoardItemId::Via(VIA), BoardItemId::Dimension(LEADER)];
    let copy = BoardClipboard::copy(&source, &items, 1.0).unwrap().unwrap();
    let mut engine = BoardEngine::new(source, 1);
    paste(&mut engine, &copy, p(30.0, 0.0));
    let board = engine.board();
    let via = board.vias.iter().find(|v| v.uuid != VIA).expect("pasted");
    let leader = (board.free.dimensions.iter())
        .find(|d| d.uuid != LEADER)
        .expect("pasted")
        .clone();
    assert_eq!(leader.measures, Some(via.uuid), "the pasted via");
    assert!(close(via.position, p(50.0, 14.0)), "{:?}", via.position);

    // The pasted via moves 2 mm up: the pasted leader's tip goes with it,
    // the source's stays.
    let mut moved = via.clone();
    moved.position.y += 2.0;
    engine
        .execute(BoardCommand::ReplaceItems {
            items: vec![BoardItem::Via(moved)],
        })
        .unwrap();
    let board = engine.board();
    let tip = |id: Uuid| {
        board
            .free
            .dimensions
            .iter()
            .find(|d| d.uuid == id)
            .unwrap()
            .start
    };
    assert!(
        close(tip(leader.uuid), p(50.0, 16.2)),
        "{:?}",
        tip(leader.uuid)
    );
    assert_eq!(tip(LEADER), p(20.0, 14.2), "the source's stays");
}

#[test]
fn a_leader_pasted_without_its_object_points_at_nothing() {
    let source = board();
    let items = [BoardItemId::Dimension(LEADER)];
    let copy = BoardClipboard::copy(&source, &items, 1.0).unwrap().unwrap();
    let mut engine = BoardEngine::new(source, 1);
    paste(&mut engine, &copy, p(30.0, 0.0));
    let pasted = (engine.board().free.dimensions.iter())
        .find(|d| d.uuid != LEADER)
        .expect("pasted");
    assert_eq!(pasted.measures, None);
}

/// #3611: dimensions on a part's pad rim and drill, and on a free pad's,
/// pasted with the part and the free pad, measure the pasted pads' circles,
/// not the source's.
#[test]
fn dimensions_on_pads_pasted_with_them_measure_the_pasted_pads() {
    let pad = |id: u128, at: (f64, f64)| {
        serde_json::json!({
            "uuid": Uuid::from_u128(id), "number": "1", "pad_type": "thru",
            "shape": "circle", "position": {"x": at.0, "y": at.1},
            "size": {"x": 1.6, "y": 1.6}, "drill": {"diameter": 0.8},
            "layers": ["TopCopper", "BottomCopper"], "net": null
        })
    };
    let mut source: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.0},
        "footprints": [{"uuid": Uuid::from_u128(0x1000), "reference": "U1",
                        "position": {"x": 10.0, "y": 10.0}, "layer": "TopCopper",
                        "pads": [pad(0x1001, (0.0, 0.0))]}],
        "free": {"pads": [pad(0x1002, (40.0, 10.0))]}
    }))
    .unwrap();
    let clicks = [
        (DimensionKind::Diameter, p(10.9, 10.0)),
        (DimensionKind::Radial, p(10.45, 10.0)),
        (DimensionKind::Diameter, p(40.9, 10.0)),
        (DimensionKind::Radial, p(40.45, 10.0)),
    ];
    let mut placed = Vec::new();
    for (i, (kind, at)) in clicks.into_iter().enumerate() {
        let id = Uuid::from_u128(0x1100 + i as u128);
        let layer = signex_types::pcb_layer::PcbLayer::Technical(
            signex_types::pcb_layer::TechnicalLayer::SilkscreenTop,
        );
        let d = crate::pcb::draw::new_circle_dimension(kind, &source, id, at, layer)
            .unwrap_or_else(|| panic!("{kind:?} at {at:?}: a circle there"));
        placed.push(d);
    }
    source.free.dimensions = placed.clone();
    let mut items = vec![
        BoardItemId::Footprint(Uuid::from_u128(0x1000)),
        BoardItemId::FreePad(Uuid::from_u128(0x1002)),
    ];
    items.extend(placed.iter().map(|d| BoardItemId::Dimension(d.uuid)));
    let copy = BoardClipboard::copy(&source, &items, 1.0).unwrap().unwrap();
    let mut engine = BoardEngine::new(source.clone(), 1);
    paste(&mut engine, &copy, p(0.0, 20.0));
    let board = engine.board();
    let pasted: Vec<&BoardDimension> = (board.free.dimensions.iter())
        .filter(|d| placed.iter().all(|s| s.uuid != d.uuid))
        .collect();
    assert_eq!(pasted.len(), placed.len());
    for (copy, original) in pasted.into_iter().zip(&placed) {
        let (named, was) = (copy.measures.expect("measures"), original.measures);
        assert_ne!(Some(named), was, "the pasted pad's, not the source's");
        let circle = crate::pcb::dimension_refit::circle_by_id(board, named).expect("found");
        let source_circle =
            crate::pcb::dimension_refit::circle_by_id(&source, was.unwrap()).expect("source");
        let shifted = p(source_circle.centre.x, source_circle.centre.y + 20.0);
        assert!(close(circle.centre, shifted), "{:?}", circle.centre);
        assert!((circle.radius - source_circle.radius).abs() < 1e-9);
        assert!(close(copy.start, shifted), "{:?}", copy.start);
    }
}

/// Two baselines on one base and first point but other further points are
/// two dimensions, not a copy of one.
#[test]
fn a_dimension_is_a_copy_only_when_every_point_matches() {
    let baseline = |further: Point| {
        let mut d = BoardDimension::new(Uuid::from_u128(7), p(0.0, 0.0), p(4.0, 0.0), 0.0);
        d.set_kind(DimensionKind::Baseline);
        d.points = vec![further];
        d
    };
    let mut target = board();
    target.free.dimensions = vec![baseline(p(10.0, 0.0))];
    let other = BoardItem::Dimension(baseline(p(12.0, 0.0)));
    assert!(!lands_on_its_kind(&target, &other), "other points");
    let same = BoardItem::Dimension(baseline(p(10.0, 0.0)));
    assert!(lands_on_its_kind(&target, &same));
}
