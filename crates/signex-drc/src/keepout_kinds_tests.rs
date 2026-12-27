//! #4355: a keepout forbids only the kinds it names, a pad by whether it is
//! drilled, and a footprint's own keepout moves with the footprint and
//! forbids its own pads too. Copper areas are not checked against keepouts
//! yet (#4356): a keepout that forbids pours or copper with a solid copper
//! zone near it on its layers is listed as not checked in full; a pour, cut
//! by the keepout as it fills, is not.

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

fn zone(n: u128, fill: &str, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    serde_json::from_value(json!({
        "uuid": id(4000 + n), "net": 1, "layer": "TopCopper", "fill_type": fill,
        "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
    }))
    .expect("a zone")
}

fn copper_area_gaps(b: &PcbBoard) -> Vec<SkippedKeepout> {
    let report = run(b, &DrcRules::new(200_000));
    (report.skipped_keepouts.into_iter())
        .filter(|s| s.reason == KeepoutGap::CopperAreas)
        .collect()
}

#[test]
fn a_keepout_with_no_solid_copper_zone_near_it_gives_no_note() {
    let mut b = keep_out(board(vec![], vec![], vec![]), KeepoutKinds::ALL_COPPER);
    b.zones.push(zone(1, "solid", (60.0, 60.0, 70.0, 70.0)));
    assert!(copper_area_gaps(&b).is_empty());
}

#[test]
fn a_solid_zone_overlapping_the_keepout_gives_one_note_and_the_run_is_incomplete() {
    let mut b = keep_out(board(vec![], vec![], vec![]), KeepoutKinds::ALL_COPPER);
    b.zones.push(zone(1, "solid", (25.0, 25.0, 35.0, 35.0)));
    let gaps = copper_area_gaps(&b);
    assert_eq!(
        gaps,
        vec![SkippedKeepout {
            keepout: id(KEEPOUT),
            reason: KeepoutGap::CopperAreas,
        }]
    );
    let report = run(&b, &DrcRules::new(200_000));
    assert!(!report.is_clean());
    assert!(!super::findings::run_is_complete(&report));
    let said: Vec<String> = (run_notes(&report).iter())
        .map(|note| note.render_en_us())
        .collect();
    let named = id(KEEPOUT).to_string();
    let notes = (said.iter()).filter(|n| n.contains("copper areas") && n.contains(&named));
    assert_eq!(notes.count(), 1, "{said:?}");
}

#[test]
fn a_pour_under_the_keepout_gives_no_note() {
    let mut b = keep_out(board(vec![], vec![], vec![]), KeepoutKinds::ALL_COPPER);
    b.zones.push(zone(1, "pour", (25.0, 25.0, 35.0, 35.0)));
    assert!(copper_area_gaps(&b).is_empty());
}

#[test]
fn a_keepout_that_forbids_neither_pours_nor_copper_gives_no_note() {
    let mut b = keep_out(board(vec![], vec![], vec![]), kinds(|k| k.no_vias = true));
    b.zones.push(zone(1, "solid", (25.0, 25.0, 35.0, 35.0)));
    assert!(copper_area_gaps(&b).is_empty());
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
