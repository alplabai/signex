//! #2906: the new dimension kinds placed from their clicks, each following
//! what it measures in the edit's own undo step: a diameter and a centre
//! mark their circle, an angular dimension its two edges, a leader's tip
//! its object. Baseline and datum points are free. A locked dimension
//! stays where it is.

use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::LinearDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_value::DimensionValue;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::draw::{
    AngularRefusal, new_angular_dimension, new_circle_dimension, new_listed_dimension, place_item,
    with_leader_object,
};
use super::item_move::move_items;
use super::{BoardCommand, BoardEngine, BoardItem, BoardItemId};

const TRACK: Uuid = Uuid::from_u128(0x10);
const LINE: Uuid = Uuid::from_u128(0x11);
const CIRCLE: Uuid = Uuid::from_u128(0x12);
const TARGET: Uuid = Uuid::from_u128(0x13);

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

fn overlay() -> PcbLayer {
    PcbLayer::Technical(TechnicalLayer::SilkscreenTop)
}

/// A track along y = 0 from the origin, a drawn line up x = 0 from it, a
/// drawn circle of radius 5 round (20, 20), and a track from (30, 30) to
/// (40, 30) for a leader to point at.
fn engine() -> BoardEngine {
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "segments": [
            {"uuid": TRACK, "start": {"x": 0.0, "y": 0.0}, "end": {"x": 10.0, "y": 0.0},
             "width": 0.3, "layer": "TopCopper", "net": 0},
            {"uuid": TARGET, "start": {"x": 30.0, "y": 30.0}, "end": {"x": 40.0, "y": 30.0},
             "width": 0.3, "layer": "TopCopper", "net": 0}
        ],
        "graphics": [
            {"uuid": LINE, "graphic_type": "line", "layer": "TopSilkscreen", "width": 0.2,
             "start": {"x": 0.0, "y": 0.0}, "end": {"x": 0.0, "y": 10.0}, "center": null},
            {"uuid": CIRCLE, "graphic_type": "circle", "layer": "TopSilkscreen", "width": 0.2,
             "start": null, "end": {"x": 25.0, "y": 20.0},
             "center": {"x": 20.0, "y": 20.0}, "radius": 5.0}
        ]
    }))
    .unwrap();
    BoardEngine::new(board, 1)
}

fn place(engine: &mut BoardEngine, dimension: LinearDimension) {
    engine
        .execute(place_item(BoardItem::Dimension(dimension)))
        .unwrap();
}

fn dimension(engine: &BoardEngine, id: Uuid) -> LinearDimension {
    let found = engine.board().free.dimensions.iter().find(|d| d.uuid == id);
    found.expect("the dimension").clone()
}

/// Put `item` in place of the item with its id: one undo step.
fn replace(engine: &mut BoardEngine, item: BoardItem) {
    engine
        .execute(BoardCommand::ReplaceItems { items: vec![item] })
        .unwrap();
}

fn track(engine: &BoardEngine, id: Uuid) -> signex_types::pcb::Segment {
    let found = engine.board().segments.iter().find(|t| t.uuid == id);
    found.expect("the track").clone()
}

fn moved_circle(engine: &BoardEngine) -> BoardItem {
    let mut circle = engine.board().graphics[1].clone();
    circle.center = Some(p(0.0, 20.0));
    circle.end = Some(p(5.0, 20.0));
    BoardItem::Graphic(circle)
}

fn moved_line(engine: &BoardEngine) -> BoardItem {
    let mut line = engine.board().graphics[0].clone();
    line.start = Some(p(4.0, 0.0));
    line.end = Some(p(4.0, 10.0));
    BoardItem::Graphic(line)
}

#[test]
fn a_diameter_and_a_centre_mark_follow_their_circle_in_the_same_step() {
    let mut engine = engine();
    let ids = [Uuid::from_u128(0x40), Uuid::from_u128(0x41)];
    for (kind, id) in [DimensionKind::Diameter, DimensionKind::CenterMark]
        .into_iter()
        .zip(ids)
    {
        assert!(
            new_circle_dimension(kind, engine.board(), id, p(60.0, 60.0), overlay()).is_none(),
            "no circle there"
        );
        let d = new_circle_dimension(kind, engine.board(), id, p(20.0, 25.5), overlay()).unwrap();
        assert_eq!((d.effective_kind(), d.measures), (Some(kind), Some(CIRCLE)));
        assert!(close(d.start, p(20.0, 20.0)) && close(d.end, p(20.0, 25.0)));
        place(&mut engine, d);
    }
    assert_eq!(dimension(&engine, ids[0]).value_text(), "⌀10.00mm");
    let placed = engine.board().free.dimensions.clone();
    let steps = engine.undo_len();
    let circle = moved_circle(&engine);
    replace(&mut engine, circle);
    assert_eq!(
        engine.undo_len(),
        steps + 1,
        "one step for the circle and both"
    );
    for id in ids {
        let followed = dimension(&engine, id);
        assert!(close(followed.start, p(0.0, 20.0)), "{followed:?}");
        assert!(close(followed.end, p(0.0, 25.0)), "{followed:?}");
    }
    engine.undo().unwrap();
    assert_eq!(
        engine.board().free.dimensions,
        placed,
        "undo takes both back"
    );
}

#[test]
fn an_angular_dimension_picks_two_straight_edges_and_follows_them() {
    let mut engine = engine();
    let id = Uuid::from_u128(0x42);
    let board = engine.board();
    let refused = |clicks| new_angular_dimension(board, id, clicks, overlay()).unwrap_err();
    let bare = (p(60.0, 60.0), p(0.2, 5.0), p(3.0, 4.0));
    assert_eq!(refused(bare), AngularRefusal::NotStraight);
    let on_the_circle = (p(5.0, 0.2), p(25.0, 20.0), p(3.0, 4.0));
    assert_eq!(refused(on_the_circle), AngularRefusal::NotStraight);
    let one_edge = (p(5.0, 0.2), p(8.0, 0.1), p(3.0, 4.0));
    assert_eq!(refused(one_edge), AngularRefusal::Parallel);
    let parallel = (p(5.0, 0.2), p(35.0, 30.1), p(3.0, 4.0));
    assert_eq!(refused(parallel), AngularRefusal::Parallel);

    let clicks = (p(5.0, 0.2), p(0.2, 5.0), p(3.0, 4.0));
    let d = new_angular_dimension(engine.board(), id, clicks, overlay()).unwrap();
    assert_eq!((d.measures, d.measures_2), (Some(TRACK), Some(LINE)));
    assert!(close(d.vertex.unwrap(), p(0.0, 0.0)));
    assert!(close(d.start, p(5.0, 0.0)) && close(d.end, p(0.0, 5.0)));
    assert!(
        (d.offset - 5.0).abs() < 1e-9,
        "the arc's radius: {}",
        d.offset
    );
    let DimensionValue::Angle(degrees) = d.value() else {
        panic!("an angle: {:?}", d.value());
    };
    assert!((degrees - 90.0).abs() < 1e-9, "{degrees}");
    place(&mut engine, d);
    let steps = engine.undo_len();
    let line = moved_line(&engine);
    replace(&mut engine, line);
    assert_eq!(engine.undo_len(), steps + 1, "one step for both");
    let followed = dimension(&engine, id);
    assert!(close(followed.vertex.unwrap(), p(4.0, 0.0)), "{followed:?}");
    assert!(close(followed.start, p(9.0, 0.0)), "the radius is kept");
    assert!((followed.offset - 5.0).abs() < 1e-9);
    assert!(close(followed.end, p(4.0, 5.0)), "{followed:?}");
    engine.undo().unwrap();
    assert!(close(dimension(&engine, id).vertex.unwrap(), p(0.0, 0.0)));
}

#[test]
fn a_leader_tip_follows_the_object_under_it_by_its_move() {
    let mut engine = engine();
    let id = Uuid::from_u128(0x43);
    let clicks = [p(30.0, 30.1), p(32.0, 33.0), p(36.0, 33.0)];
    let d = new_listed_dimension(DimensionKind::Leader, id, &clicks, overlay()).unwrap();
    assert_eq!(
        (d.start, d.points.clone(), d.end),
        (clicks[0], vec![clicks[1]], clicks[2])
    );
    assert_eq!(d.measures, None, "the object is found on the board");
    let d = with_leader_object(engine.board(), d);
    assert_eq!(d.measures, Some(TARGET));
    let free = new_listed_dimension(
        DimensionKind::Leader,
        id,
        &[p(60.0, 60.0), p(61.0, 61.0)],
        overlay(),
    )
    .unwrap();
    assert_eq!(with_leader_object(engine.board(), free).measures, None);
    place(&mut engine, d);

    // The track moves 2 mm right and 1 mm up: the tip alone goes with it.
    let mut moved = track(&engine, TARGET);
    moved.start = p(32.0, 31.0);
    moved.end = p(42.0, 31.0);
    let steps = engine.undo_len();
    replace(&mut engine, BoardItem::Segment(moved));
    assert_eq!(engine.undo_len(), steps + 1);
    let followed = dimension(&engine, id);
    assert!(close(followed.start, p(32.0, 31.1)), "{followed:?}");
    assert_eq!((followed.points[0], followed.end), (clicks[1], clicks[2]));

    // Moved together, the leader moves once, not twice.
    let both: BTreeSet<_> = [BoardItemId::Dimension(id), BoardItemId::Segment(TARGET)].into();
    let commands = move_items(engine.board(), &both, p(1.0, 0.0)).unwrap();
    engine.execute_batch(commands).unwrap();
    assert!(close(dimension(&engine, id).start, p(33.0, 31.1)));
    // Moved alone, it stays where it is put.
    let alone: BTreeSet<_> = [BoardItemId::Dimension(id)].into();
    let commands = move_items(engine.board(), &alone, p(0.0, 2.0)).unwrap();
    engine.execute_batch(commands).unwrap();
    assert!(close(dimension(&engine, id).start, p(33.0, 33.1)));
}

#[test]
fn baseline_and_datum_points_are_free_and_move_with_the_dimension() {
    let mut engine = engine();
    let (base, datum) = (Uuid::from_u128(0x44), Uuid::from_u128(0x45));
    let clicks = [p(0.0, 0.0), p(4.0, 0.0), p(10.0, 0.0)];
    let b = new_listed_dimension(DimensionKind::Baseline, base, &clicks, overlay()).unwrap();
    assert_eq!(
        (b.start, b.end, b.points.clone()),
        (clicks[0], clicks[1], vec![clicks[2]])
    );
    assert_eq!(b.value(), DimensionValue::Lengths(vec![4.0, 10.0]));
    assert!(new_listed_dimension(DimensionKind::Baseline, base, &clicks[..1], overlay()).is_none());
    let d = new_listed_dimension(DimensionKind::Datum, datum, &clicks, overlay()).unwrap();
    assert_eq!(
        (d.origin, d.end),
        (Some(clicks[0]), clicks[2]),
        "end: the farthest"
    );
    assert_eq!(d.points, clicks[1..].to_vec());
    assert_eq!(d.value(), DimensionValue::Lengths(vec![4.0, 10.0]));
    assert!(new_listed_dimension(DimensionKind::Datum, datum, &clicks[..1], overlay()).is_none());
    place(&mut engine, b);
    place(&mut engine, d);
    let before = engine.board().free.dimensions.clone();
    let mut moved = track(&engine, TRACK);
    moved.end = p(10.0, 3.0);
    replace(&mut engine, BoardItem::Segment(moved));
    assert_eq!(engine.board().free.dimensions, before, "free points");

    let ids: BTreeSet<_> = [BoardItemId::Dimension(datum)].into();
    let commands = move_items(engine.board(), &ids, p(0.0, 5.0)).unwrap();
    engine.execute_batch(commands).unwrap();
    let moved = dimension(&engine, datum);
    assert_eq!(moved.origin, Some(p(0.0, 5.0)), "the origin goes with it");
    assert_eq!(moved.points, vec![p(4.0, 5.0), p(10.0, 5.0)]);
}

#[test]
fn a_locked_dimension_of_a_new_kind_follows_nothing() {
    let mut engine = engine();
    let mut placed = Vec::new();
    let circle = new_circle_dimension(
        DimensionKind::Diameter,
        engine.board(),
        Uuid::from_u128(0x46),
        p(20.0, 25.5),
        overlay(),
    );
    let angle = new_angular_dimension(
        engine.board(),
        Uuid::from_u128(0x47),
        (p(5.0, 0.2), p(0.2, 5.0), p(3.0, 4.0)),
        overlay(),
    );
    let tip = [p(30.0, 30.1), p(36.0, 33.0)];
    let leader = new_listed_dimension(
        DimensionKind::Leader,
        Uuid::from_u128(0x48),
        &tip,
        overlay(),
    )
    .map(|d| with_leader_object(engine.board(), d));
    for mut d in [circle.unwrap(), angle.unwrap(), leader.unwrap()] {
        d.locked = true;
        placed.push(d.clone());
        place(&mut engine, d);
    }
    let circle = moved_circle(&engine);
    replace(&mut engine, circle);
    let line = moved_line(&engine);
    replace(&mut engine, line);
    let mut moved = track(&engine, TARGET);
    moved.start = p(32.0, 31.0);
    replace(&mut engine, BoardItem::Segment(moved));
    assert_eq!(engine.board().free.dimensions, placed);
}
