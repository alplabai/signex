//! #3201: a placed part's pocket that overlaps another cutout or pocket, or
//! cuts copper on the face it is milled from, is a finding.

use signex_types::pcb::{Footprint, PcbBoard, Point};
use signex_types::pcb_sketch::{BoardSketch, PcbCutout};
use signex_types::sketch::attr::PocketSide;

use crate::tests::{board, footprint, id, track};
use crate::{DrcRules, ViolationKind, run};
use pcb_geom::ItemRef;

/// A 2 x 2 mm square centred on (`x`, `y`), in whatever frame it is used.
fn square(n: u128, x: f64, y: f64, through: bool) -> PcbCutout {
    PcbCutout {
        uuid: id(n),
        boundary: vec![
            Point::new(x - 1.0, y - 1.0),
            Point::new(x + 1.0, y - 1.0),
            Point::new(x + 1.0, y + 1.0),
            Point::new(x - 1.0, y + 1.0),
        ],
        edge_radius: 0.0,
        through,
        depth: (!through).then_some(0.6),
        side: PocketSide::Top,
    }
}

/// Part `n` at (`x`, 10) on `layer`, with one pocket at its origin.
fn pocketed(n: u128, x: f64, layer: &str) -> Footprint {
    let mut fp = footprint(n, Vec::new());
    fp.position = Point::new(x, 10.0);
    fp.layer = layer.into();
    fp.cutouts = vec![square(0x500 + n, 0.0, 0.0, false)];
    if layer.starts_with("Bottom") {
        fp.cutouts[0].side = PocketSide::Bottom;
    }
    fp
}

fn kinds(b: &PcbBoard, kind: ViolationKind) -> Vec<Vec<ItemRef>> {
    run(b, &DrcRules::new(200_000))
        .violations
        .into_iter()
        .filter(|v| v.kind == kind)
        .map(|v| v.items)
        .collect()
}

#[test]
fn two_parts_whose_pockets_overlap_are_named_together() {
    let b = board(
        vec![
            pocketed(1, 10.0, "TopCopper"),
            pocketed(2, 11.0, "TopCopper"),
        ],
        vec![],
        vec![],
    );
    let found = kinds(&b, ViolationKind::PocketOverlap);
    assert_eq!(
        found,
        vec![vec![
            ItemRef::Footprint(id(1001)),
            ItemRef::Footprint(id(1002))
        ]]
    );
    let apart = board(
        vec![
            pocketed(1, 10.0, "TopCopper"),
            pocketed(2, 20.0, "TopCopper"),
        ],
        vec![],
        vec![],
    );
    assert!(kinds(&apart, ViolationKind::PocketOverlap).is_empty());
}

#[test]
fn a_parts_pocket_over_a_board_sketch_cutout_names_the_part() {
    let mut b = board(vec![pocketed(1, 10.0, "TopCopper")], vec![], vec![]);
    b.sketch = Some(BoardSketch {
        cutouts: vec![square(0x600, 10.5, 10.0, true)],
        ..BoardSketch::default()
    });
    assert_eq!(
        kinds(&b, ViolationKind::PocketOverlap),
        vec![vec![ItemRef::Footprint(id(1001))]]
    );
}

#[test]
fn a_pocket_cuts_copper_only_on_its_own_face() {
    let top_track = track(1, (5.0, 10.0), (15.0, 10.0), 1, "TopCopper");
    let bottom_track = track(2, (5.0, 10.0), (15.0, 10.0), 1, "BottomCopper");
    let b = board(
        vec![pocketed(1, 10.0, "TopCopper")],
        vec![top_track.clone(), bottom_track.clone()],
        vec![],
    );
    assert_eq!(
        kinds(&b, ViolationKind::PocketCopper),
        vec![vec![ItemRef::Track(id(2001)), ItemRef::Footprint(id(1001))]]
    );
    // The same part flipped cuts the bottom track instead.
    let b = board(
        vec![pocketed(1, 10.0, "BottomCopper")],
        vec![top_track, bottom_track],
        vec![],
    );
    assert_eq!(
        kinds(&b, ViolationKind::PocketCopper),
        vec![vec![ItemRef::Track(id(2002)), ItemRef::Footprint(id(1001))]]
    );
}

#[test]
fn a_board_without_pockets_has_no_pocket_findings() {
    let mut fp = footprint(1, Vec::new());
    fp.cutouts = vec![square(0x700, 0.0, 0.0, true), square(0x701, 0.5, 0.0, true)];
    let b = board(vec![fp], vec![], vec![]);
    assert!(kinds(&b, ViolationKind::PocketOverlap).is_empty());
    assert!(kinds(&b, ViolationKind::PocketCopper).is_empty());
}
