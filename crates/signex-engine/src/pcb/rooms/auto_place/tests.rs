//! #2941: Auto Place inside rooms. Every part lands in its room without
//! overlap, the same weights give the same placement, and each priority
//! pulls the result its way when its weight goes up.

use pcb_geom::RectNm;
use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point, Room, RoomOutline, RoomSource};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::*;
use crate::pcb::rooms::arrange::placed_box;
use crate::pcb::rooms::{BoxMm, inner_box};

const SHEET: u128 = 0xA;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// A part with one 2 x 2 mm pad on `net` (0: none), linked to the sheet,
/// with the placement roles `roles`.
fn part(n: u128, reference: &str, at: (f64, f64), net: u32, roles: &str, locked: bool) -> Value {
    let pad_net = if net == 0 {
        Value::Null
    } else {
        json!({"number": net, "name": format!("N{net}")})
    };
    let properties = if roles.is_empty() {
        json!([])
    } else {
        json!([{"key": "Placement", "value": roles}])
    };
    json!({
        "uuid": id(n), "reference": reference,
        "position": {"x": at.0, "y": at.1}, "layer": "TopCopper", "locked": locked,
        "pads": [{"uuid": id(n + 500), "number": "1", "pad_type": "smd", "shape": "circle",
                  "position": {"x": 0.0, "y": 0.0}, "size": {"x": 2.0, "y": 2.0},
                  "drill": null, "layers": ["TopCopper"], "net": pad_net}],
        "properties": properties,
        "schematic_link": {"sheet": [id(SHEET)], "units": [id(n + 900)]},
    })
}

/// A 60 x 40 mm board with `parts` and one room over `(x, y, w, h)`.
fn board(room: (f64, f64, f64, f64), parts: Vec<Value>) -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": id(1),
        "setup": {"grid_size": 0.5},
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 60.0, "y": 0.0},
            {"x": 60.0, "y": 40.0}, {"x": 0.0, "y": 40.0}
        ],
        "footprints": parts,
    }))
    .expect("the fixture board");
    let (x, y, w, h) = room;
    let outline = RoomOutline::Rect {
        x_mm: x,
        y_mm: y,
        w_mm: w,
        h_mm: h,
    };
    let mut r = Room::drawn(id(100), "dcdc".into(), "#A058C8", outline);
    r.source = Some(RoomSource {
        sheet: InstancePath::from_chain(vec![id(SHEET)]),
        channel: None,
    });
    board.rooms.push(r);
    board
}

/// Only `priority` weighs, by `weight`.
fn only(priority: Priority, weight: f64) -> AutoPlaceOptions {
    let mut weights = Weights {
        connection: 0.0,
        thermal: 0.0,
        separation: 0.0,
        edges: 0.0,
    };
    match priority {
        Priority::Connection => weights.connection = weight,
        Priority::Thermal => weights.thermal = weight,
        Priority::Separation => weights.separation = weight,
        Priority::Edges => weights.edges = weight,
    }
    AutoPlaceOptions {
        weights,
        ..AutoPlaceOptions::default()
    }
}

/// The board after the plan's moves.
fn placed(board: &PcbBoard, options: &AutoPlaceOptions) -> (PcbBoard, AutoPlacePlan) {
    let plan = auto_place(board, options);
    let mut after = board.clone();
    for m in &plan.moves {
        let fp = after.footprints.iter_mut().find(|f| f.uuid == m.footprint);
        fp.expect("a moved part").position = m.to;
    }
    (after, plan)
}

fn box_of(board: &PcbBoard, n: u128) -> RectNm {
    let fp = board.footprints.iter().find(|f| f.uuid == id(n));
    placed_box(fp.expect("the part")).expect("a box")
}

fn holds(inner: &BoxMm, b: &RectNm) -> bool {
    inner.holds(&BoxMm {
        min: Point::new(pcb_geom::nm_to_mm(b.min.x), pcb_geom::nm_to_mm(b.min.y)),
        max: Point::new(pcb_geom::nm_to_mm(b.max.x), pcb_geom::nm_to_mm(b.max.y)),
    })
}

#[test]
fn every_part_lands_inside_its_room_without_overlap_and_a_rerun_agrees() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 1, "", false),
        part(2, "U2", (8.0, 35.0), 1, "hot", false),
        part(3, "U3", (11.0, 35.0), 2, "noisy", false),
        part(4, "U4", (14.0, 35.0), 2, "sensitive", false),
        part(5, "U5", (15.0, 10.0), 0, "", true),
    ];
    let b = board((10.0, 5.0, 30.0, 20.0), parts);
    let options = AutoPlaceOptions::default();
    let (after, plan) = placed(&b, &options);
    assert!(plan.not_placed.is_empty(), "{:?}", plan.not_placed);
    let moved: Vec<Uuid> = plan.moves.iter().map(|m| m.footprint).collect();
    assert_eq!(moved.len(), 4);
    assert!(!moved.contains(&id(5)), "a locked part stays");
    let inner = inner_box(&after.rooms[0]).expect("an inner box");
    let boxes: Vec<RectNm> = (1..=5).map(|n| box_of(&after, n)).collect();
    for (k, b) in boxes.iter().enumerate().take(4) {
        assert!(holds(&inner, b), "U{} is inside its room", k + 1);
    }
    for (i, a) in boxes.iter().enumerate() {
        for b in boxes.iter().skip(i + 1) {
            assert!(!overlaps(a, b), "no two bodies overlap");
        }
    }
    assert_eq!(auto_place(&b, &options), plan, "the same placement");
    let unturned = |m: &PlacedPart| m.room == "dcdc" && m.rotation == 0.0 && !m.bottom;
    assert!(plan.moves.iter().all(unturned));
}

#[test]
fn a_heavier_connection_weight_pulls_a_part_towards_the_parts_it_shares_nets_with() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 1, "", false),
        part(9, "U9", (45.0, 15.0), 1, "", true),
    ];
    let b = board((10.0, 10.0, 40.0, 10.0), parts);
    let distance = |options: AutoPlaceOptions| {
        let (after, _) = placed(&b, &options);
        score::centre_distance(&box_of(&after, 1), &box_of(&after, 9))
    };
    let off = distance(only(Priority::Connection, 0.0));
    let on = distance(only(Priority::Connection, 3.0));
    assert!(on < off, "connection pulls U1 to U9: {on} < {off}");
}

#[test]
fn a_heavier_thermal_weight_keeps_two_hot_parts_the_thermal_gap_apart() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 0, "hot", false),
        part(9, "U9", (12.0, 15.0), 0, "hot", true),
    ];
    let b = board((10.0, 10.0, 40.0, 10.0), parts);
    let gap = |options: AutoPlaceOptions| {
        let (after, _) = placed(&b, &options);
        score::box_gap(&box_of(&after, 1), &box_of(&after, 9))
    };
    let off = gap(only(Priority::Thermal, 0.0));
    let on = gap(only(Priority::Thermal, 1.0));
    assert!(on > off, "thermal pushes the hot parts apart: {on} > {off}");
    assert!(on >= DEFAULT_THERMAL_GAP_MM - 1e-6, "{on}");
}

#[test]
fn a_heavier_separation_weight_keeps_a_sensitive_part_away_from_a_noisy_one() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 0, "sensitive", false),
        part(9, "U9", (12.0, 15.0), 0, "noisy", true),
    ];
    let b = board((10.0, 10.0, 40.0, 10.0), parts);
    let gap = |options: AutoPlaceOptions| {
        let (after, _) = placed(&b, &options);
        score::box_gap(&box_of(&after, 1), &box_of(&after, 9))
    };
    let off = gap(only(Priority::Separation, 0.0));
    let on = gap(only(Priority::Separation, 2.0));
    assert!(on > off, "separation pushes them apart: {on} > {off}");
    assert!(on >= DEFAULT_SEPARATION_GAP_MM - 1e-6, "{on}");
}

#[test]
fn a_heavier_edges_weight_moves_a_connector_towards_the_board_edge() {
    let parts = vec![part(1, "J1", (5.0, 38.0), 0, "", false)];
    let b = board((20.0, 12.0, 20.0, 24.0), parts);
    let region = crate::pcb::rooms::plan::board_region(&b);
    let edge = |options: AutoPlaceOptions| {
        let (after, _) = placed(&b, &options);
        score::edge_distance(&box_of(&after, 1), &region)
    };
    let off = edge(only(Priority::Edges, 0.0));
    let on = edge(only(Priority::Edges, 5.0));
    assert!(on < off, "edges pulls the connector out: {on} < {off}");
}

#[test]
fn the_scores_before_and_after_are_reported_per_priority() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 1, "", false),
        part(9, "U9", (45.0, 15.0), 1, "", true),
    ];
    let b = board((10.0, 10.0, 40.0, 10.0), parts);
    let plan = auto_place(&b, &only(Priority::Connection, 1.0));
    assert!(plan.after.connection < plan.before.connection);
    assert_eq!(plan.rooms, vec!["dcdc".to_string()]);
}

#[test]
fn a_part_with_no_free_place_is_reported_and_stays() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 0, "", false),
        part(9, "U9", (12.0, 12.0), 0, "", true),
    ];
    // The room is just big enough for the locked part.
    let b = board((10.0, 10.0, 4.0, 4.0), parts);
    let plan = auto_place(&b, &AutoPlaceOptions::default());
    assert!(plan.moves.is_empty());
    assert_eq!(plan.not_placed.len(), 1);
    assert_eq!(plan.not_placed[0].footprint, id(1));
    assert_eq!(plan.not_placed[0].reason, NotPlacedReason::NoSpace);
}

#[test]
fn only_the_rooms_named_are_placed() {
    let parts = vec![part(1, "U1", (5.0, 35.0), 0, "", false)];
    let b = board((10.0, 10.0, 40.0, 10.0), parts);
    let options = AutoPlaceOptions {
        rooms: vec![id(999)],
        ..AutoPlaceOptions::default()
    };
    let plan = auto_place(&b, &options);
    assert!(plan.rooms.is_empty() && plan.moves.is_empty());
}

#[test]
fn weights_read_over_the_defaults_and_refuse_what_is_not_a_weight() {
    let w = Weights::parse("connection:3, edges:5").expect("weights");
    let read = (w.connection, w.thermal, w.separation, w.edges);
    assert_eq!(read, (3.0, 1.0, 1.0, 5.0));
    assert_eq!(Weights::parse("").expect("empty"), Weights::default());
    let bad_lists = [
        "speed:1",
        "thermal:-1",
        "thermal:x",
        "thermal",
        "edges:1,edges:2",
    ];
    for bad in bad_lists {
        assert!(Weights::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn roles_come_from_the_placement_property_and_connector_designators() {
    let b = board(
        (10.0, 10.0, 40.0, 10.0),
        vec![
            part(1, "U1", (0.0, 0.0), 0, "hot, Sensitive", false),
            part(2, "J3", (0.0, 0.0), 0, "", false),
            part(3, "JP1", (0.0, 0.0), 0, "", false),
        ],
    );
    let roles: Vec<PartRoles> = b.footprints.iter().map(PartRoles::of).collect();
    assert!(roles[0].hot && roles[0].sensitive && !roles[0].noisy);
    assert!(roles[1].connector);
    assert!(!roles[2].connector, "a jumper is no connector");
}

/// The roles `words` (comma separated) of part `n`, as a mark names them.
fn marked(n: u128, words: &str) -> (Uuid, PartRoles) {
    let mut roles = PartRoles::default();
    for word in words.split(',') {
        assert!(roles.set(word), "{word} is a role");
    }
    (id(n), roles)
}

#[test]
fn marks_count_as_the_weight_says_and_for_the_run_only() {
    // Neither part has a `Placement` property: only the marks make them hot.
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 0, "", false),
        part(9, "U9", (12.0, 15.0), 0, "", true),
    ];
    let b = board((10.0, 10.0, 40.0, 10.0), parts);
    let gap = |options: AutoPlaceOptions| {
        let (after, _) = placed(&b, &options);
        score::box_gap(&box_of(&after, 1), &box_of(&after, 9))
    };
    let marks = vec![marked(1, "hot"), marked(9, "hot")];
    let with = |weight: f64| {
        gap(AutoPlaceOptions {
            marks: marks.clone(),
            ..only(Priority::Thermal, weight)
        })
    };
    let unmarked = gap(only(Priority::Thermal, 1.0));
    assert!(with(1.0) > unmarked, "the marks push the hot parts apart");
    assert!(with(1.0) >= DEFAULT_THERMAL_GAP_MM - 1e-6, "{}", with(1.0));
    assert_eq!(with(0.0), unmarked, "at weight 0 a mark counts for nothing");
    let property = b.footprints[0].properties.is_empty() && b.footprints[1].properties.is_empty();
    assert!(property, "a mark writes no property");
}

#[test]
fn a_mark_replaces_the_placement_property_for_the_run() {
    // U1 is `hot` by property; marked `sensitive` it is no thermal pair of
    // the hot U9, so the thermal weight no longer pushes it away.
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 0, "hot", false),
        part(9, "U9", (12.0, 15.0), 0, "hot", true),
    ];
    let b = board((10.0, 10.0, 40.0, 10.0), parts);
    let gap = |options: AutoPlaceOptions| {
        let (after, _) = placed(&b, &options);
        score::box_gap(&box_of(&after, 1), &box_of(&after, 9))
    };
    let by_property = gap(only(Priority::Thermal, 1.0));
    let replaced = gap(AutoPlaceOptions {
        marks: vec![marked(1, "sensitive")],
        ..only(Priority::Thermal, 1.0)
    });
    assert!(
        by_property >= DEFAULT_THERMAL_GAP_MM - 1e-6,
        "{by_property}"
    );
    assert!(replaced < by_property, "{replaced} < {by_property}");
    // A connector by designator stays one under a mark.
    let j = board(
        (20.0, 12.0, 20.0, 24.0),
        vec![part(1, "J1", (5.0, 38.0), 0, "", false)],
    );
    let roles = marked(1, "hot").1.with_designator_role(&j.footprints[0]);
    assert!(roles.hot && roles.connector);
}

/// #2985: with `rooms=[A]`, a part of the nested room B (a child sheet of
/// A's) is B's, not A's, and B is not placed: it stays where it is.
#[test]
fn a_part_of_a_nested_room_not_named_stays() {
    const CHILD: u128 = 0xB;
    let mut child = part(2, "U2", (40.0, 15.0), 0, "", false);
    child["schematic_link"]["sheet"] = json!([id(SHEET), id(CHILD)]);
    let parts = vec![part(1, "U1", (5.0, 35.0), 0, "", false), child];
    let mut b = board((0.0, 0.0, 60.0, 40.0), parts);
    let outline = RoomOutline::Rect {
        x_mm: 35.0,
        y_mm: 10.0,
        w_mm: 10.0,
        h_mm: 10.0,
    };
    let mut nested = Room::drawn(id(101), "ldo".into(), "#58A0C8", outline);
    nested.source = Some(RoomSource {
        sheet: InstancePath::from_chain(vec![id(SHEET), id(CHILD)]),
        channel: None,
    });
    b.rooms.push(nested);
    let options = AutoPlaceOptions {
        rooms: vec![id(100)],
        ..AutoPlaceOptions::default()
    };
    let plan = auto_place(&b, &options);
    assert_eq!(plan.rooms, ["dcdc"]);
    assert!(
        plan.moves.iter().all(|m| m.footprint != id(2)),
        "U2 is the nested room's: {:?}",
        plan.moves
    );
}

/// A top-copper keepout over the local `(x0, y0)..(x1, y1)` that forbids
/// components.
fn components_keepout(n: u128, rect: (f64, f64, f64, f64)) -> signex_types::pcb_sketch::PcbKeepout {
    use signex_types::pcb_layer::{CopperLayer, PcbLayer};
    let (x0, y0, x1, y1) = rect;
    signex_types::pcb_sketch::PcbKeepout {
        uuid: id(n),
        boundary: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .iter()
            .map(|&(x, y)| Point::new(x, y))
            .collect(),
        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
        forbids: signex_types::sketch::attr::KeepoutKinds {
            no_components: true,
            ..Default::default()
        },
    }
}

/// #4357 review: a locked part at (45, 15) owns a components keepout over
/// its local (-10, -5)..(0, 5), board (35, 10)..(45, 20); a part on its net
/// pulled towards it stays out of that area, as it does of a board-sketch
/// keepout there.
#[test]
fn a_components_keepout_a_part_owns_keeps_the_placed_part_out() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 1, "", false),
        part(9, "U9", (45.0, 15.0), 1, "", true),
    ];
    let mut b = board((10.0, 10.0, 40.0, 10.0), parts);
    b.footprints[1].keepouts = vec![components_keepout(0x70, (-10.0, -5.0, 0.0, 5.0))];
    let (after, plan) = placed(&b, &only(Priority::Connection, 3.0));
    assert!(plan.not_placed.is_empty(), "{:?}", plan.not_placed);
    let at = |x, y| PointNm::from_mm(Point::new(x, y), "test keepout").expect("in range");
    let kept = RectNm::new(at(35.0, 10.0), at(45.0, 20.0));
    let u1 = box_of(&after, 1);
    assert!(
        !overlaps(&u1, &kept),
        "U1 at {u1:?} is outside U9's keepout"
    );
}

/// Hakan's control case: the same area as a board-sketch keepout keeps the
/// part out too.
#[test]
fn a_board_sketch_components_keepout_keeps_the_placed_part_out() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 1, "", false),
        part(9, "U9", (45.0, 15.0), 1, "", true),
    ];
    let mut b = board((10.0, 10.0, 40.0, 10.0), parts);
    b.sketch = Some(signex_types::pcb_sketch::BoardSketch {
        keepouts: vec![components_keepout(0x72, (35.0, 10.0, 45.0, 20.0))],
        ..Default::default()
    });
    let (after, plan) = placed(&b, &only(Priority::Connection, 3.0));
    assert!(plan.not_placed.is_empty(), "{:?}", plan.not_placed);
    let at = |x, y| PointNm::from_mm(Point::new(x, y), "test keepout").expect("in range");
    let kept = RectNm::new(at(35.0, 10.0), at(45.0, 20.0));
    let u1 = box_of(&after, 1);
    assert!(!overlaps(&u1, &kept), "U1 at {u1:?} is outside the keepout");
}

/// #4357 review: an unlocked part placed after another, owning a
/// components keepout over its local (-6, -6)..(0, 6), takes its keepout
/// with it and does not put it over the part placed before it.
#[test]
fn a_parts_own_keepout_does_not_land_over_a_part_placed_before_it() {
    let parts = vec![
        part(1, "U1", (5.0, 35.0), 0, "", false),
        part(2, "U2", (8.0, 35.0), 0, "", false),
    ];
    let mut b = board((10.0, 10.0, 40.0, 10.0), parts);
    b.footprints[1].keepouts = vec![components_keepout(0x73, (-6.0, -6.0, 0.0, 6.0))];
    let (after, plan) = placed(&b, &AutoPlaceOptions::default());
    assert!(plan.not_placed.is_empty(), "{:?}", plan.not_placed);
    assert_eq!(plan.moves.len(), 2, "{plan:?}");
    let owner = after.footprints.iter().find(|f| f.uuid == id(2));
    let keepout = owner
        .expect("U2")
        .placed_keepouts()
        .next()
        .expect("its keepout");
    let corners =
        (keepout.boundary.iter()).map(|&p| PointNm::from_mm(p, "test keepout").expect("in range"));
    let area = RectNm::bounding(corners).expect("an area");
    let u1 = box_of(&after, 1);
    assert!(
        !overlaps(&u1, &area),
        "U2's keepout {area:?} stays off U1 at {u1:?}"
    );
}

/// A part's own components keepout does not keep the part itself out, as
/// the check does not flag its own body: one over the whole room still
/// lets its owner in.
#[test]
fn a_parts_own_components_keepout_does_not_keep_it_out() {
    let parts = vec![part(1, "U1", (5.0, 35.0), 0, "", false)];
    let mut b = board((10.0, 10.0, 40.0, 10.0), parts);
    // U1 at (5, 35): its local (0, -30)..(50, -10) is the room's area.
    b.footprints[0].keepouts = vec![components_keepout(0x71, (0.0, -30.0, 50.0, -10.0))];
    let plan = auto_place(&b, &AutoPlaceOptions::default());
    assert!(plan.not_placed.is_empty(), "{:?}", plan.not_placed);
    assert_eq!(plan.moves.len(), 1, "{plan:?}");
}

/// #4414 review: a locked top part owns a top-copper components keepout
/// over the whole room. It keeps a top part out, but not a bottom part,
/// as the design rule check reads a body against its own side's copper.
#[test]
fn a_parts_top_only_keepout_does_not_keep_a_bottom_part_out() {
    let with_u1 = |u1: Value| {
        let parts = vec![u1, part(9, "U9", (45.0, 15.0), 0, "", true)];
        let mut b = board((10.0, 10.0, 40.0, 10.0), parts);
        // U9 at (45, 15): its local (-35, -5)..(5, 5) is the room's area.
        b.footprints[1].keepouts = vec![components_keepout(0x74, (-35.0, -5.0, 5.0, 5.0))];
        auto_place(&b, &AutoPlaceOptions::default())
    };
    let top = with_u1(part(1, "U1", (5.0, 35.0), 0, "", false));
    assert_eq!(top.not_placed.len(), 1, "a top part is kept out: {top:?}");

    let mut bottom = part(1, "U1", (5.0, 35.0), 0, "", false);
    bottom["layer"] = json!("BottomCopper");
    bottom["pads"][0]["layers"] = json!(["BottomCopper"]);
    let plan = with_u1(bottom);
    assert!(plan.not_placed.is_empty(), "{:?}", plan.not_placed);
    assert_eq!(plan.moves.len(), 1, "{plan:?}");
}
