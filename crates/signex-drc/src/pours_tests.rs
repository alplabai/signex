//! #3616: the check reads each pour's fill as copper of the pour's net and
//! measures it against other nets' copper and other pours, at the pour's
//! clearance. Run DRC fills the board as it is; these tests hand the pour
//! check fills made by hand, as a fill fault would leave them.

use pcb_geom::{
    PickKind, PointNm, Polygon, ZoneFill, collect_copper, layer_mask, no_net_copper, zone_fills,
};
use serde_json::json;
use signex_types::pcb::{BoardText, PadType, PcbBoard, Point, Zone};

use super::pours::{PourCopper, pour_violations};
use super::tests::{board, footprint, id, pad, track, via};
use super::*;

const RULE: i64 = 200_000;

/// A pour of `net` on `layer` over the rectangle `(x0, y0, x1, y1)` mm.
pub(super) fn pour(
    n: u128,
    net: u32,
    layer: &str,
    rect: (f64, f64, f64, f64),
    clearance: f64,
) -> Zone {
    let (x0, y0, x1, y1) = rect;
    serde_json::from_value(json!({
        "uuid": id(4000 + n), "net": net, "layer": layer, "fill_type": "pour",
        "clearance": clearance,
        "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
    }))
    .expect("a pour")
}

fn zone_item(n: u128) -> ItemRef {
    ItemRef::Zone {
        zone: id(4000 + n),
        kind: PickKind::Polygons,
    }
}

fn nm(mm: f64) -> i64 {
    (mm * 1_000_000.0).round() as i64
}

fn ring(rect: (f64, f64, f64, f64)) -> Vec<PointNm> {
    let (x0, y0, x1, y1) = rect;
    let p = |x: f64, y: f64| PointNm::new(nm(x), nm(y));
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

/// A fill drawn by hand: the pour at `index` of `board` holding `pieces`.
pub(super) fn hand_fill(board: &PcbBoard, index: usize, pieces: Vec<Polygon>) -> ZoneFill {
    let zone = &board.zones[index];
    ZoneFill {
        zone: zone.uuid,
        index,
        net: zone.net,
        layers: layer_mask(std::iter::once(zone.layer.as_str())),
        pieces,
        islands: Vec::new(),
        joined: Vec::new(),
    }
}

pub(super) fn rect_piece(rect: (f64, f64, f64, f64)) -> Polygon {
    Polygon::new(ring(rect), Vec::new())
}

/// The pour check of `board` with the pours' copper taken from `fills`.
fn check_fills(board: &PcbBoard, fills: &[ZoneFill]) -> Vec<Violation> {
    let (items, no_net) = (collect_copper(board), no_net_copper(board));
    pour_violations(
        &PourCopper::new(board, fills, &OneWorker),
        &items,
        &no_net,
        &OneWorker,
    )
}

/// Workers whose last job ends first.
struct LastFirst;

impl Workers for LastFirst {
    fn run(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        (0..count).rev().for_each(job);
    }
}

#[test]
fn copper_checked_in_groups_gives_the_same_findings_in_the_same_order() {
    let tracks = (0u32..600).map(|n| {
        let y = f64::from(n);
        track(n.into(), (0.0, y), (10.0, y), 2, "TopCopper")
    });
    let mut b = board(vec![], tracks.collect(), vec![]);
    b.zones
        .push(pour(1, 1, "TopCopper", (0.0, 0.0, 10.0, 600.0), 0.5));
    let over_all = [hand_fill(&b, 0, vec![rect_piece((0.0, -1.0, 10.0, 600.0))])];
    let one = check_fills(&b, &over_all);
    assert_eq!(one.len(), 600);
    let (items, no_net) = (collect_copper(&b), no_net_copper(&b));
    let grouped = pour_violations(
        &PourCopper::new(&b, &over_all, &LastFirst),
        &items,
        &no_net,
        &LastFirst,
    );
    assert_eq!(grouped, one);
}

fn of_kind(found: &[Violation], kind: ViolationKind) -> Vec<&Violation> {
    found.iter().filter(|v| v.kind == kind).collect()
}

/// A net-1 pour on top over (0, 0)..(10, 10), clearance 0.5 mm, and a
/// net-2 track on top along y = `track_y` (copper 0.125 mm either side).
fn pour_and_track(track_y: f64) -> PcbBoard {
    let mut b = board(
        vec![],
        vec![track(1, (0.0, track_y), (10.0, track_y), 2, "TopCopper")],
        vec![],
    );
    b.zones
        .push(pour(1, 1, "TopCopper", (0.0, 0.0, 10.0, 10.0), 0.5));
    b
}

#[test]
fn a_fill_hand_edited_closer_than_the_clearance_to_a_track_is_reported() {
    let b = pour_and_track(12.0);
    // The track's copper starts at 11.875 mm: 0.275 mm from a fill up to 11.6.
    let close = hand_fill(&b, 0, vec![rect_piece((0.0, 0.0, 10.0, 11.6))]);
    let found = check_fills(&b, &[close]);
    assert_eq!(found.len(), 1, "{found:?}");
    let v = &found[0];
    assert_eq!(v.kind, ViolationKind::Clearance);
    assert_eq!(v.items, [ItemRef::Track(id(2001)), zone_item(1)]);
    assert_eq!(v.nets, (2, 1));
    assert_eq!(v.required_nm, 500_000);
    assert!((274_000..=276_000).contains(&v.measured_nm), "{v:?}");
    assert_eq!(v.layers, layer_mask(std::iter::once("TopCopper")));

    // The same board as filled: the fill keeps 0.5 mm, nothing to report.
    assert!(run(&b, &DrcRules::new(RULE)).is_clean());
}

#[test]
fn the_gap_a_fill_needs_is_the_pours_own_then_the_pour_clearance_then_the_clearance() {
    let mut b = pour_and_track(12.0);
    // A fill 0.275 mm from the track; the rule it is held to.
    let required = |b: &PcbBoard| {
        let close = hand_fill(b, 0, vec![rect_piece((0.0, 0.0, 10.0, 11.6))]);
        let found = check_fills(b, &[close]);
        of_kind(&found, ViolationKind::Clearance)
            .first()
            .map(|v| v.required_nm)
    };
    b.zones[0].clearance = 0.0;
    b.setup = Some(
        serde_json::from_value(json!({"clearance": 0.1, "pour_clearance": 0.3})).expect("a setup"),
    );
    assert_eq!(required(&b), Some(300_000), "the pour clearance");
    b.setup = Some(serde_json::from_value(json!({"clearance": 0.25})).expect("a setup"));
    assert_eq!(required(&b), None, "0.25 mm clearance: 0.275 passes");
    b.zones[0].clearance = 0.4;
    assert_eq!(required(&b), Some(400_000), "the pour's own");
}

/// A clearance that is no positive length (negative, 0, NaN) is unset at
/// every step of the chain, so the next step or the 0.2 mm default holds.
#[test]
fn a_clearance_that_is_no_positive_length_falls_through_to_the_next() {
    let mut b = pour_and_track(12.0);
    // A fill 0.175 mm from the track.
    let required = |b: &PcbBoard| {
        let close = hand_fill(b, 0, vec![rect_piece((0.0, 0.0, 10.0, 11.7))]);
        let found = check_fills(b, &[close]);
        of_kind(&found, ViolationKind::Clearance)
            .first()
            .map(|v| v.required_nm)
    };
    b.zones[0].clearance = -1.0;
    assert_eq!(required(&b), Some(200_000), "the default");
    b.zones[0].clearance = f64::NAN;
    b.setup = Some(
        serde_json::from_value(json!({"clearance": 0.25, "pour_clearance": -0.3}))
            .expect("a setup"),
    );
    assert_eq!(required(&b), Some(250_000), "the board clearance");
}

/// A pour whose clearance the geometry cannot hold (over 1 km) is not
/// filled, so a run measures nothing for it and finds no violation; a fill
/// handed in for it is not measured either. Since #4013 the run names the
/// failed fill and is not clean (it was clean before, with nothing said).
#[test]
fn a_pour_whose_clearance_is_no_length_has_no_fill_to_measure() {
    let mut b = pour_and_track(12.0);
    b.zones[0].clearance = 2.0e6;
    assert!(zone_fills(&b).of(0).is_none(), "no fill");
    let report = run(&b, &DrcRules::new(RULE));
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert_eq!(
        report.failed_fills,
        [pcb_geom::FailedFill {
            zone: b.zones[0].uuid,
            why: pcb_geom::Unfilled::Clearance,
        }]
    );
    assert!(!report.is_clean());
    let over = hand_fill(&b, 0, vec![rect_piece((0.0, 0.0, 10.0, 12.0))]);
    assert!(check_fills(&b, &[over]).is_empty());
}

#[test]
fn a_fill_touching_an_other_net_pad_is_a_short() {
    // A net-2 pad 1 mm square at (12, 5): from x = 11.5 mm.
    let part = footprint(1, vec![pad(1, (12.0, 5.0), 2, PadType::Smd, "TopCopper")]);
    let mut b = board(vec![part], vec![], vec![]);
    b.zones
        .push(pour(1, 1, "TopCopper", (0.0, 0.0, 10.0, 10.0), 0.5));
    let pad_item = ItemRef::Pad {
        footprint: id(1001),
        pad: id(1),
    };

    let touching = hand_fill(&b, 0, vec![rect_piece((0.0, 0.0, 11.5, 10.0))]);
    let found = check_fills(&b, &[touching]);
    let shorts = of_kind(&found, ViolationKind::Short);
    assert_eq!(shorts.len(), 1, "{found:?}");
    assert_eq!(shorts[0].items, [pad_item, zone_item(1)]);
    assert_eq!(shorts[0].nets, (2, 1));
    assert_eq!(found.len(), 1, "a short only: {found:?}");

    // A fill over the whole pad, no edge near it, is a short too.
    let over = hand_fill(&b, 0, vec![rect_piece((0.0, 0.0, 20.0, 10.0))]);
    let found = check_fills(&b, &[over]);
    assert_eq!(of_kind(&found, ViolationKind::Short).len(), 1, "{found:?}");

    // In a hole of the fill, 0.3 mm round the pad, it is a clearance hit.
    let hole = ring((11.2, 4.2, 12.8, 5.8));
    let holed = Polygon::new(ring((0.0, 0.0, 20.0, 10.0)), vec![hole]);
    let found = check_fills(&b, &[hand_fill(&b, 0, vec![holed])]);
    let clearances = of_kind(&found, ViolationKind::Clearance);
    assert_eq!(clearances.len(), 1, "{found:?}");
    assert_eq!(clearances[0].measured_nm, 300_000);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_fill_is_measured_from_a_vias_bare_barrel_where_its_ring_was_removed() {
    // A net-2 via at (5, 5), ring 0.3 mm, barrel 0.15 mm, in a 0.9 mm
    // square hole of a net-1 fill on Inner 1 (clearance 0.2 mm): 0.15 mm
    // from the ring, 0.3 mm from the barrel.
    let fill_for = |b: &PcbBoard| {
        let hole = ring((4.55, 4.55, 5.45, 5.45));
        let piece = Polygon::new(ring((0.0, 0.0, 10.0, 10.0)), vec![hole]);
        hand_fill(b, 0, vec![piece])
    };
    let on_inner = |removed: &[&str]| {
        let mut v = via(1, (5.0, 5.0), 2);
        v.removed_rings = removed.iter().map(|t| t.to_string()).collect();
        let mut b = board(vec![], vec![], vec![v]);
        b.zones
            .push(pour(1, 1, "Inner1Copper", (0.0, 0.0, 10.0, 10.0), 0.2));
        b
    };
    let kept = on_inner(&[]);
    let found = check_fills(&kept, &[fill_for(&kept)]);
    let clearances = of_kind(&found, ViolationKind::Clearance);
    assert_eq!(clearances.len(), 1, "the ring: {found:?}");
    assert_eq!(clearances[0].items, [ItemRef::Via(id(3001)), zone_item(1)]);
    let bare = on_inner(&["Inner1Copper"]);
    let found = check_fills(&bare, &[fill_for(&bare)]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn two_pours_whose_fills_overlap_are_a_short_and_the_later_pours_clearance_holds() {
    let mut b = board(vec![], vec![], vec![]);
    let mut first = pour(1, 1, "TopCopper", (0.0, 0.0, 10.0, 10.0), 1.0);
    first.priority = 1;
    b.zones.push(first);
    b.zones
        .push(pour(2, 2, "TopCopper", (8.0, 0.0, 20.0, 10.0), 0.3));
    let first_fill = hand_fill(&b, 0, vec![rect_piece((0.0, 0.0, 10.0, 10.0))]);

    let over = hand_fill(&b, 1, vec![rect_piece((8.0, 0.0, 20.0, 10.0))]);
    let found = check_fills(&b, &[first_fill.clone(), over]);
    let shorts = of_kind(&found, ViolationKind::Short);
    assert_eq!(shorts.len(), 1, "{found:?}");
    assert_eq!(shorts[0].items, [zone_item(1), zone_item(2)]);
    assert_eq!(shorts[0].nets, (1, 2));

    // 0.2 mm apart: under the 0.3 mm of the pour that fills second.
    let near = hand_fill(&b, 1, vec![rect_piece((10.2, 0.0, 20.0, 10.0))]);
    let found = check_fills(&b, &[first_fill, near]);
    let clearances = of_kind(&found, ViolationKind::Clearance);
    assert_eq!(clearances.len(), 1, "{found:?}");
    assert_eq!(clearances[0].required_nm, 300_000);
    assert_eq!(clearances[0].measured_nm, 200_000);

    // As filled, the second keeps its clearance from the first.
    let report = run(&b, &DrcRules::new(RULE));
    assert!(report.is_clean(), "{report:?}");
}

#[test]
fn a_correctly_filled_board_is_clean() {
    // A net-1 pour with thermal relief round its own pad, crossed by a
    // net-2 track, round a net-3 pad, a net-4 via and a string on copper,
    // overlapped by a net-5 pour of a lower priority.
    let parts = footprint(
        1,
        vec![
            pad(1, (-5.0, -5.0), 3, PadType::Smd, "TopCopper"),
            pad(2, (-5.0, 5.0), 1, PadType::Smd, "TopCopper"),
        ],
    );
    let mut b = board(
        vec![parts],
        vec![track(1, (0.0, -2.0), (6.0, -2.0), 2, "TopCopper")],
        vec![via(1, (5.0, 5.0), 4)],
    );
    b.texts.push(BoardText {
        uuid: id(6001),
        text: "T".into(),
        position: Point::new(-5.0, -8.0),
        layer: "TopCopper".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    });
    let mut main = pour(1, 1, "TopCopper", (-10.0, -10.0, 10.0, 10.0), 0.3);
    main.priority = 1;
    main.thermal_relief = true;
    main.thermal_gap = 0.3;
    main.thermal_width = 0.3;
    b.zones.push(main);
    b.zones
        .push(pour(2, 5, "TopCopper", (8.0, -10.0, 20.0, 10.0), 0.3));

    let fills = zone_fills(&b);
    for index in 0..2 {
        let fill = fills.of(index).expect("filled");
        assert!(!fill.pieces.is_empty(), "pour {index} holds copper");
    }
    let report = run(&b, &DrcRules::new(RULE));
    assert!(report.is_clean(), "{:?}", report.violations);
    let (items, no_net) = (collect_copper(&b), no_net_copper(&b));
    let found = pour_violations(
        &PourCopper::new(&b, fills.iter(), &OneWorker),
        &items,
        &no_net,
        &OneWorker,
    );
    assert!(found.is_empty(), "{found:?}");
}
