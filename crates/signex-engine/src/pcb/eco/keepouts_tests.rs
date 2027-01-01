//! #4355: a library footprint holds no keepouts yet, so an update from the
//! library keeps the part's own keepouts, in the template's top-side form
//! (the replace flips the template for a bottom-side part), with uuids of
//! the update's own. Library footprints that hold keepouts are phase 2.

use signex_types::pcb::{Footprint, PcbBoard, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_sketch::PcbKeepout;
use signex_types::sketch::attr::KeepoutKinds;

use super::fixture::*;
use super::*;
use crate::pcb::BoardCommand;

const LAND: u128 = 0x4355;

fn own_keepout(layer: CopperLayer) -> PcbKeepout {
    PcbKeepout {
        uuid: u(0x4356),
        boundary: [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)]
            .iter()
            .map(|&(x, y)| Point::new(x, y))
            .collect(),
        layers: vec![PcbLayer::Copper(layer)],
        forbids: KeepoutKinds {
            no_vias: true,
            ..KeepoutKinds::default()
        },
    }
}

/// U1 from version 1.0.0 of the land, on `layer` with a keepout of its own
/// on `keepout_layer`, and the board and list for its part now resolving
/// to 1.1.0.
fn update(layer: &str, keepout_layer: CopperLayer) -> (PcbBoard, EcoChangeList) {
    let old = resolved("ANT", LAND, "1.0.0", &["1"]);
    let mut placed = board_fp(0xa1, "U1", "ANT", &[0x201], &old, (20.0, 10.0));
    placed.layer = layer.into();
    placed.keepouts = vec![own_keepout(keepout_layer)];
    let pcb = board(vec![placed]);
    let design = Design::new(
        pcb.clone(),
        vec![part(
            "U1",
            &[0x201],
            "ANT",
            Ok(resolved("ANT", LAND, "1.1.0", &["1"])),
        )],
        netlist(&[]),
    );
    (pcb, design.diff())
}

fn with_of(list: &EcoChangeList) -> Footprint {
    match list
        .row(&EcoKey::ChangeFootprint(u(0xa1)))
        .map(|row| &row.change)
    {
        Some(EcoChange::ChangeFootprint { with, .. }) => (**with).clone(),
        other => panic!("U1 has no footprint row: {other:?}"),
    }
}

#[test]
fn a_library_update_keeps_a_top_side_parts_own_keepouts() {
    let (mut pcb, list) = update("TopCopper", CopperLayer::Top);
    let with = with_of(&list);
    assert_eq!(with.keepouts.len(), 1);
    assert_eq!(
        with.keepouts[0].boundary,
        own_keepout(CopperLayer::Top).boundary
    );
    assert_eq!(
        with.keepouts[0].layers,
        own_keepout(CopperLayer::Top).layers
    );
    assert_ne!(with.keepouts[0].uuid, own_keepout(CopperLayer::Top).uuid);
    BoardCommand::ReplaceFootprint {
        footprint: u(0xa1),
        with: Box::new(with),
    }
    .apply(&mut pcb)
    .unwrap();
    assert_eq!(
        pcb.footprints[0].keepouts[0].layers,
        vec![PcbLayer::Copper(CopperLayer::Top)]
    );
}

#[test]
fn a_library_update_keeps_a_bottom_side_parts_keepouts_on_the_bottom() {
    let (mut pcb, list) = update("BottomCopper", CopperLayer::Bottom);
    let with = with_of(&list);
    // The template is top-side: the keepout rides in it on the top ...
    assert_eq!(
        with.keepouts[0].layers,
        vec![PcbLayer::Copper(CopperLayer::Top)]
    );
    BoardCommand::ReplaceFootprint {
        footprint: u(0xa1),
        with: Box::new(with),
    }
    .apply(&mut pcb)
    .unwrap();
    // ... and the replace flips it back with the part.
    assert_eq!(pcb.footprints[0].layer, "BottomCopper");
    assert_eq!(
        pcb.footprints[0].keepouts[0].layers,
        vec![PcbLayer::Copper(CopperLayer::Bottom)]
    );
}

/// A bottom part's keepout on a mechanical layer of a pair (#4331) keeps
/// that layer through an update: it rides in the template on the partner
/// and the replace, flipping through the same pairs, puts it back.
#[test]
fn a_library_update_keeps_a_bottom_parts_mechanical_keepout_layer() {
    use signex_types::pcb_layer::MechanicalLayer;
    use signex_types::pcb_mechanical_pairs::MechanicalPairs;
    let mech = |n| PcbLayer::Mechanical(MechanicalLayer::new(n).unwrap());
    let old = resolved("ANT", LAND, "1.0.0", &["1"]);
    let mut placed = board_fp(0xa1, "U1", "ANT", &[0x201], &old, (20.0, 10.0));
    placed.layer = "BottomCopper".into();
    let mut keepout = own_keepout(CopperLayer::Bottom);
    keepout.layers = vec![mech(1)];
    placed.keepouts = vec![keepout];
    let mut pcb = board(vec![placed]);
    pcb.options.mechanical_pairs = MechanicalPairs::try_from(vec![(1, 2)]).unwrap();
    let design = Design::new(
        pcb.clone(),
        vec![part(
            "U1",
            &[0x201],
            "ANT",
            Ok(resolved("ANT", LAND, "1.1.0", &["1"])),
        )],
        netlist(&[]),
    );
    let with = with_of(&design.diff());
    assert_eq!(with.keepouts[0].layers, vec![mech(2)]);
    BoardCommand::ReplaceFootprint {
        footprint: u(0xa1),
        with: Box::new(with),
    }
    .apply(&mut pcb)
    .unwrap();
    assert_eq!(pcb.footprints[0].keepouts[0].layers, vec![mech(1)]);
}
