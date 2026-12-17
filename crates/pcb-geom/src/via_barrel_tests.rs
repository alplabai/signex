use super::*;
use signex_types::pcb::{LayerDef, PcbBoard, Point, Segment, Via, ViaType};
use signex_types::pcb_arc::TrackArc;
use uuid::Uuid;

/// Centre of top copper to centre of bottom copper in the stack a 1.6 mm
/// board without a stored stack shows: half of 0.035, the FR-4 core
/// (1.6 − 2 × 0.035 − 2 × 0.01) and half of 0.035.
const THROUGH_BARREL_MM: f64 = 1.545;

fn track(n: u128, (ax, ay): (f64, f64), (bx, by): (f64, f64), layer: &str, net: u32) -> Segment {
    Segment {
        locked: false,
        attributes: Default::default(),
        uuid: Uuid::from_u128(n),
        start: Point::new(ax, ay),
        end: Point::new(bx, by),
        width: 0.2,
        layer: layer.into(),
        net,
        unknown_columns: Default::default(),
    }
}

fn via(n: u128, (x, y): (f64, f64), net: u32) -> Via {
    Via {
        attributes: Default::default(),
        uuid: Uuid::from_u128(n),
        position: Point::new(x, y),
        diameter: 0.6,
        drill: 0.3,
        layers: Vec::new(),
        net,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        via_type: ViaType::Through,
        unknown_columns: Default::default(),
    }
}

fn board(segments: Vec<Segment>, vias: Vec<Via>) -> PcbBoard {
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        uuid: Uuid::nil(),
        version: 1,
        generator: String::new(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints: Vec::new(),
        segments,
        vias,
        zones: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        free: Default::default(),
        unknown: Default::default(),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_via_the_route_changes_layers_through_counts_its_barrel() {
    // 4 mm on top into the via, 3 mm on the bottom out of it.
    let b = board(
        vec![
            track(1, (0.0, 0.0), (4.0, 0.0), "TopCopper", 1),
            track(2, (4.0, 0.0), (4.0, 3.0), "BottomCopper", 1),
        ],
        vec![via(10, (4.0, 0.0), 1)],
    );
    assert!(close(net_via_barrels_mm(&b, 1), THROUGH_BARREL_MM));
    let matched = net_matched_length_mm(&b, 1).unwrap();
    assert!(close(matched, 7.0 + THROUGH_BARREL_MM), "{matched}");
}

#[test]
fn a_via_left_on_one_layer_or_on_another_net_adds_nothing() {
    let b = board(
        vec![
            track(1, (0.0, 0.0), (4.0, 0.0), "TopCopper", 1),
            // Net 2 leaves net 1's via on the bottom: not net 1's route.
            track(2, (4.0, 0.0), (4.0, 3.0), "BottomCopper", 2),
        ],
        vec![via(10, (4.0, 0.0), 1)],
    );
    assert_eq!(net_via_barrels_mm(&b, 1), 0.0);
    assert!(close(net_matched_length_mm(&b, 1).unwrap(), 4.0));
    assert_eq!(net_via_barrels_mm(&b, 0), 0.0);
}

#[test]
fn a_copper_arc_leaving_the_via_counts_its_barrel() {
    // 4 mm on top into the via, then a bottom copper arc out of it: the
    // routed length counts the arc, so the barrel between them counts too.
    let mut b = board(
        vec![track(1, (0.0, 0.0), (4.0, 0.0), "TopCopper", 1)],
        vec![via(10, (4.0, 0.0), 1)],
    );
    b.free.arcs.push(TrackArc {
        uuid: Uuid::from_u128(2),
        start: Point::new(4.0, 0.0),
        mid: Point::new(5.0, 1.0),
        end: Point::new(6.0, 0.0),
        width: 0.2,
        layer: "BottomCopper".into(),
        net: 1,
        locked: false,
        end_cap: Default::default(),
    });
    let barrels = net_via_barrels_mm(&b, 1);
    assert!(close(barrels, THROUGH_BARREL_MM), "{barrels}");
}

#[test]
fn a_track_ending_outside_the_via_pad_is_not_through_it() {
    let b = board(
        vec![
            track(1, (0.0, 0.0), (4.0, 0.0), "TopCopper", 1),
            // 0.5 mm from the centre of a 0.6 mm via: outside its pad.
            track(2, (4.5, 0.0), (4.5, 3.0), "BottomCopper", 1),
        ],
        vec![via(10, (4.0, 0.0), 1)],
    );
    assert_eq!(net_via_barrels_mm(&b, 1), 0.0);
}

#[test]
fn a_blind_via_counts_an_inner_layer_between_the_ends_it_names() {
    // A 1.6 mm four-layer board with no stored stack: mask 0.01, copper
    // 0.035, dielectric (1.6 − 2 × 0.01 − 4 × 0.035) / 3 = 0.48 mm. Top
    // copper centre to Inner1 copper centre: 0.0175 + 0.48 + 0.0175.
    const TOP_TO_INNER1_MM: f64 = 0.515;
    let mut blind = via(10, (4.0, 0.0), 1);
    blind.via_type = ViaType::Blind;
    blind.layers = vec!["TopCopper".into(), "Inner2Copper".into()];
    let mut b = board(
        vec![
            track(1, (0.0, 0.0), (4.0, 0.0), "TopCopper", 1),
            // Leaves on Inner1, a layer the via spans but does not name.
            track(2, (4.0, 0.0), (4.0, 3.0), "Inner1Copper", 1),
        ],
        vec![blind],
    );
    b.layers = ["TopCopper", "Inner1Copper", "Inner2Copper", "BottomCopper"]
        .iter()
        .enumerate()
        .map(|(i, name)| LayerDef {
            id: i as u8,
            name: (*name).into(),
            layer_type: "signal".into(),
            display_name: String::new(),
        })
        .collect();
    let barrels = net_via_barrels_mm(&b, 1);
    assert!(close(barrels, TOP_TO_INNER1_MM), "{barrels}");
}

/// #3499: where the via's ring was removed, a track end on the old ring
/// but off the barrel does not leave the via there; one on the barrel does.
#[test]
fn a_removed_ring_counts_only_a_track_ending_on_the_barrel() {
    let mut v = via(10, (4.0, 0.0), 1);
    v.removed_rings = vec!["BottomCopper".into()];
    // Ring radius 0.3 mm, drill radius 0.15 mm: 4.25 is on the old ring.
    let on_old_ring = board(
        vec![
            track(1, (0.0, 0.0), (4.0, 0.0), "TopCopper", 1),
            track(2, (4.25, 0.0), (4.25, 3.0), "BottomCopper", 1),
        ],
        vec![v.clone()],
    );
    assert_eq!(net_via_barrels_mm(&on_old_ring, 1), 0.0);
    let on_barrel = board(
        vec![
            track(1, (0.0, 0.0), (4.0, 0.0), "TopCopper", 1),
            track(2, (4.1, 0.0), (4.1, 3.0), "BottomCopper", 1),
        ],
        vec![v],
    );
    assert!(close(net_via_barrels_mm(&on_barrel, 1), THROUGH_BARREL_MM));
}
