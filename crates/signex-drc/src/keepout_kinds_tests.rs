//! #4355: a keepout forbids only the kinds it names, a pad by whether it is
//! drilled, and a footprint's own keepout moves with the footprint and
//! forbids its own pads too. #4356: a keepout that forbids pours or copper
//! catches a solid copper zone whose area overlaps its own on a shared
//! layer; a pour, cut by the keepout as it fills, is not tested.

use pcb_geom::ItemRef;
use serde_json::json;
use signex_i18n::RenderTranslatable as _;
use signex_types::pcb::{DrillDef, Footprint, PadType, PcbBoard, Point, Zone};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_sketch::{BoardSketch, PcbKeepout};
use signex_types::sketch::attr::KeepoutKinds;

use super::findings::run_notes;
use super::tests::{board, footprint, id, pad, track, via};
use super::*;

const KEEPOUT: u128 = 0x4355;

/// A keepout over `(x0, y0)`..`(x1, y1)` on top copper forbidding `forbids`.
fn keepout(rect: (f64, f64, f64, f64), forbids: KeepoutKinds) -> PcbKeepout {
    let (x0, y0, x1, y1) = rect;
    PcbKeepout {
        uuid: id(KEEPOUT),
        boundary: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .iter()
            .map(|&(x, y)| Point::new(x, y))
            .collect(),
        layers: vec![PcbLayer::Copper(CopperLayer::Top)],
        forbids,
    }
}

/// `b` with a sketch keepout 10 x 10 mm at (20, 20).
fn keep_out(mut b: PcbBoard, forbids: KeepoutKinds) -> PcbBoard {
    b.sketch = Some(BoardSketch {
        keepouts: vec![keepout((20.0, 20.0, 30.0, 30.0), forbids)],
        ..BoardSketch::default()
    });
    b
}

fn kinds(set: impl Fn(&mut KeepoutKinds)) -> KeepoutKinds {
    let mut kinds = KeepoutKinds::default();
    set(&mut kinds);
    kinds
}

fn hits(b: &PcbBoard) -> Vec<Vec<ItemRef>> {
    (run(b, &DrcRules::new(200_000)).violations.into_iter())
        .filter(|v| v.kind == ViolationKind::Keepout)
        .map(|v| v.items)
        .collect()
}

fn drilled(n: u128, at: (f64, f64)) -> signex_types::pcb::Pad {
    let mut p = pad(n, at, 1, PadType::Thru, "TopCopper");
    p.drill = Some(DrillDef {
        diameter: 0.5,
        shape: String::new(),
        slot: None,
    });
    p
}

fn pad_ref(fp: u128, n: u128) -> ItemRef {
    ItemRef::Pad {
        footprint: id(1000 + fp),
        pad: id(n),
    }
}

#[test]
fn a_tracks_only_keepout_lets_a_via_and_a_pad_through() {
    let crossing = track(1, (15.0, 25.0), (35.0, 25.0), 0, "TopCopper");
    let inside = via(1, (25.0, 22.0), 2);
    let surface = pad(11, (27.0, 27.0), 1, PadType::Smd, "TopCopper");
    let b = keep_out(
        board(
            vec![footprint(1, vec![surface])],
            vec![crossing],
            vec![inside],
        ),
        kinds(|k| k.no_routing = true),
    );
    assert_eq!(hits(&b), vec![vec![ItemRef::Track(id(2001))]]);
}

#[test]
fn a_vias_only_keepout_catches_a_via_not_a_track() {
    let crossing = track(1, (15.0, 25.0), (35.0, 25.0), 0, "TopCopper");
    let inside = via(1, (25.0, 22.0), 2);
    let b = keep_out(
        board(vec![], vec![crossing], vec![inside]),
        kinds(|k| k.no_vias = true),
    );
    assert_eq!(hits(&b), vec![vec![ItemRef::Via(id(3001))]]);
}

#[test]
fn an_smd_pad_keepout_catches_an_smd_pad_not_a_through_hole_pad() {
    let surface = pad(11, (22.0, 22.0), 1, PadType::Smd, "TopCopper");
    let pads = vec![surface, drilled(12, (27.0, 27.0))];
    let b = keep_out(
        board(vec![footprint(1, pads)], vec![], vec![]),
        kinds(|k| k.no_smd_pads = true),
    );
    assert_eq!(hits(&b), vec![vec![pad_ref(1, 11)]]);
}

#[test]
fn a_th_pad_keepout_catches_a_through_hole_pad_not_an_smd_pad() {
    let surface = pad(11, (22.0, 22.0), 1, PadType::Smd, "TopCopper");
    let pads = vec![surface, drilled(12, (27.0, 27.0))];
    let b = keep_out(
        board(vec![footprint(1, pads)], vec![], vec![]),
        kinds(|k| k.no_th_pads = true),
    );
    assert_eq!(hits(&b), vec![vec![pad_ref(1, 12)]]);
}

/// A part at `at` owning a vias-only keepout over its local (0, 0)..(4, 4).
fn part_with_keepout(at: (f64, f64)) -> Footprint {
    let mut part = footprint(2, Vec::new());
    part.position = Point::new(at.0, at.1);
    part.keepouts = vec![keepout((0.0, 0.0, 4.0, 4.0), kinds(|k| k.no_vias = true))];
    part
}

#[test]
fn a_footprint_owned_keepout_moves_and_flips_with_its_footprint() {
    let near = via(1, (22.0, 22.0), 2);
    let placed = board(
        vec![part_with_keepout((20.0, 20.0))],
        vec![],
        vec![near.clone()],
    );
    assert_eq!(hits(&placed), vec![vec![ItemRef::Via(id(3001))]]);

    let moved = board(vec![part_with_keepout((50.0, 50.0))], vec![], vec![near]);
    assert!(hits(&moved).is_empty(), "{:?}", hits(&moved));

    // Flipped, its keepout keeps the bottom copper clear, not the top.
    let mut flipped = part_with_keepout((20.0, 20.0));
    pcb_geom::flip_footprint(&mut flipped, &Default::default());
    assert_eq!(
        flipped.keepouts[0].layers,
        vec![PcbLayer::Copper(CopperLayer::Bottom)]
    );
}

#[test]
fn an_owned_keepout_forbids_its_own_pads() {
    let mut part = footprint(1, vec![pad(11, (2.0, 2.0), 1, PadType::Smd, "TopCopper")]);
    part.position = Point::new(20.0, 20.0);
    part.keepouts = vec![keepout(
        (0.0, 0.0, 4.0, 4.0),
        kinds(|k| k.no_smd_pads = true),
    )];
    let b = board(vec![part], vec![], vec![]);
    assert_eq!(hits(&b), vec![vec![pad_ref(1, 11)]]);
}

/// A part's own components keepout does not flag the part's own body; it
/// flags another part's body under it.
#[test]
fn an_owned_components_keepout_does_not_flag_its_own_body() {
    // Each body is its pad's extent, as in the components keepout test.
    let mut owner = footprint(1, vec![pad(11, (2.0, 2.0), 1, PadType::Smd, "TopCopper")]);
    owner.position = Point::new(20.0, 20.0);
    owner.keepouts = vec![keepout(
        (0.0, 0.0, 4.0, 4.0),
        kinds(|k| k.no_components = true),
    )];
    let b = board(vec![owner.clone()], vec![], vec![]);
    assert!(hits(&b).is_empty(), "{:?}", hits(&b));

    let mut other = footprint(2, vec![pad(21, (2.0, 2.0), 1, PadType::Smd, "TopCopper")]);
    other.position = Point::new(21.0, 21.0);
    let b = board(vec![owner, other], vec![], vec![]);
    assert_eq!(hits(&b), vec![vec![ItemRef::Footprint(id(1002))]]);
}

/// A zone `fill` of `net` on `layer` over the rectangle, uuid `4000 + n`.
fn zone_on(n: u128, fill: &str, layer: &str, net: u32, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    serde_json::from_value(json!({
        "uuid": id(4000 + n), "net": net, "layer": layer, "fill_type": fill,
        "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
    }))
    .expect("a zone")
}

fn zone(n: u128, fill: &str, rect: (f64, f64, f64, f64)) -> Zone {
    zone_on(n, fill, "TopCopper", 1, rect)
}

/// The zones a run of `b` finds inside a keepout, and its keepout gaps.
fn zone_hits(b: &PcbBoard) -> (Vec<uuid::Uuid>, Vec<SkippedKeepout>) {
    let report = run(b, &DrcRules::new(200_000));
    let zones = (report.violations.iter())
        .filter(|v| v.kind == ViolationKind::Keepout)
        .flat_map(|v| v.items.iter())
        .filter_map(|item| match item {
            ItemRef::Zone { zone, .. } => Some(*zone),
            _ => None,
        })
        .collect();
    (zones, report.skipped_keepouts)
}

/// #4356: a solid zone crossing an all-copper keepout is one finding, and
/// the keepout is checked in full: no keepout is listed as not checked.
#[test]
fn a_solid_zone_crossing_the_keepout_is_one_finding_and_no_gap() {
    let mut b = keep_out(board(vec![], vec![], vec![]), KeepoutKinds::ALL_COPPER);
    b.zones.push(zone(1, "solid", (25.0, 25.0, 35.0, 35.0)));
    let (zones, gaps) = zone_hits(&b);
    assert_eq!(zones, vec![id(4001)]);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// `no_copper` keeps out solid copper of every net, a named one included.
#[test]
fn a_no_copper_keepout_catches_a_solid_zone_of_a_named_net() {
    let copper = kinds(|k| k.no_copper = true);
    let mut b = keep_out(board(vec![], vec![], vec![]), copper);
    b.zones.push(zone_on(
        1,
        "solid",
        "TopCopper",
        3,
        (25.0, 25.0, 35.0, 35.0),
    ));
    assert_eq!(zone_hits(&b).0, vec![id(4001)]);
}

/// A solid zone that stands in a keepout zone's hole is clear of it
/// (#4345: a hole is a hole).
#[test]
fn a_solid_zone_in_the_keepouts_hole_is_no_finding() {
    let keepout: Zone = serde_json::from_value(json!({
        "uuid": id(KEEPOUT), "layer": "TopCopper", "fill_type": "keepout",
        "outline": [{"x": 20.0, "y": 20.0}, {"x": 30.0, "y": 20.0},
                    {"x": 30.0, "y": 30.0}, {"x": 20.0, "y": 30.0}],
        "holes": [[{"x": 23.0, "y": 23.0}, {"x": 27.0, "y": 23.0},
                   {"x": 27.0, "y": 27.0}, {"x": 23.0, "y": 27.0}]],
    }))
    .expect("a keepout zone");
    let mut b = board(vec![], vec![], vec![]);
    b.zones.push(keepout);
    b.zones.push(zone(1, "solid", (24.0, 24.0, 26.0, 26.0)));
    assert!(zone_hits(&b).0.is_empty());
}

/// A triangle keepout and a solid zone in the empty corner of its box: the
/// boxes meet, the areas do not, so there is no finding.
#[test]
fn a_solid_zone_meeting_only_the_keepouts_box_is_no_finding() {
    let mut triangle = keepout((20.0, 20.0, 30.0, 30.0), KeepoutKinds::ALL_COPPER);
    triangle.boundary = vec![
        Point::new(20.0, 20.0),
        Point::new(30.0, 20.0),
        Point::new(20.0, 30.0),
    ];
    let mut b = board(vec![], vec![], vec![]);
    b.sketch = Some(BoardSketch {
        keepouts: vec![triangle],
        ..BoardSketch::default()
    });
    b.zones.push(zone(1, "solid", (27.0, 27.0, 29.0, 29.0)));
    assert!(zone_hits(&b).0.is_empty());
}

/// A pad's teardrop is solid copper: one that reaches into an all-copper
/// keepout is one finding, naming the teardrop; the pad outside is none.
#[test]
fn a_pad_teardrop_crossing_the_keepout_is_one_finding() {
    let outside = pad(11, (17.0, 25.0), 1, PadType::Smd, "TopCopper");
    let mut b = keep_out(
        board(vec![footprint(1, vec![outside])], vec![], vec![]),
        KeepoutKinds::ALL_COPPER,
    );
    b.zones.push(zone_on(
        2,
        signex_types::zone_teardrop::TEARDROP_FILL,
        "TopCopper",
        1,
        (17.5, 24.5, 21.0, 25.5),
    ));
    assert_eq!(
        hits(&b),
        vec![vec![ItemRef::Zone {
            zone: id(4002),
            kind: pcb_geom::PickKind::of_zone(&b.zones[0]).unwrap_or(pcb_geom::PickKind::Other),
        }]]
    );
}

#[test]
fn a_solid_zone_on_another_layer_is_no_finding() {
    let mut b = keep_out(board(vec![], vec![], vec![]), KeepoutKinds::ALL_COPPER);
    b.zones.push(zone_on(
        1,
        "solid",
        "BottomCopper",
        1,
        (25.0, 25.0, 35.0, 35.0),
    ));
    assert!(zone_hits(&b).0.is_empty());
}

/// A pour's fill is cut by the keepout, so its outline is no finding.
#[test]
fn a_pour_under_the_keepout_is_no_finding() {
    let mut b = keep_out(board(vec![], vec![], vec![]), KeepoutKinds::ALL_COPPER);
    b.zones.push(zone(1, "pour", (25.0, 25.0, 35.0, 35.0)));
    assert!(zone_hits(&b).0.is_empty());
}

#[test]
fn a_keepout_that_forbids_neither_pours_nor_copper_lets_a_solid_zone_through() {
    let mut b = keep_out(board(vec![], vec![], vec![]), kinds(|k| k.no_vias = true));
    b.zones.push(zone(1, "solid", (25.0, 25.0, 35.0, 35.0)));
    assert!(zone_hits(&b).0.is_empty());
}

/// A keepout a file saves with no kind forbidden still loads, keeps
/// nothing out, and is listed as not checked with its note, so the run is
/// not complete; a via inside it is no finding.
#[test]
fn a_keepout_that_keeps_nothing_out_is_noted_and_the_run_is_incomplete() {
    let inside = via(1, (25.0, 22.0), 2);
    let b = keep_out(board(vec![], vec![], vec![inside]), KeepoutKinds::default());
    let report = run(&b, &DrcRules::new(200_000));
    assert_eq!(
        report.skipped_keepouts,
        vec![SkippedKeepout {
            keepout: id(KEEPOUT),
            reason: KeepoutGap::KeepsNothing,
        }]
    );
    assert_eq!(report.count(ViolationKind::Keepout), 0);
    assert!(!super::findings::run_is_complete(&report));
    let said: Vec<String> = (run_notes(&report).iter())
        .map(|note| note.render_en_us())
        .collect();
    let named = id(KEEPOUT).to_string();
    let notes = (said.iter()).filter(|n| n.contains("keeps nothing out") && n.contains(&named));
    assert_eq!(notes.count(), 1, "{said:?}");
}
