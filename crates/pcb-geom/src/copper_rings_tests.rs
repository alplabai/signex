//! #3499: on a layer whose ring Remove Unused Pad Shapes took off, a via's
//! or pad's copper is only its plated barrel, a disc of the drill's size;
//! the full pieces, which decide whether a ring is used, keep every ring.

use std::collections::BTreeSet;

use signex_types::pcb::{DrillDef, LayerSizes, PadType};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use uuid::Uuid;

use super::*;
use crate::net_graph::{net_graph, net_graph_all_rings};
use crate::tool_fixture::{MM, empty_board, pad_part, track, via, zone};

fn bit(layer: CopperLayer) -> u32 {
    1 << layer_bit(layer)
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("an inner layer"))
}

fn removed(tokens: &[&str]) -> Vec<String> {
    tokens.iter().map(|t| t.to_string()).collect()
}

/// The radius of each disc of `pieces` on `layer`.
fn radii_on(pieces: &[(u32, Shape)], layer: CopperLayer) -> Vec<i64> {
    pieces_on(pieces.to_vec(), bit(layer))
        .map(|shape| match shape {
            Shape::Disc { radius, .. } => radius,
            other => panic!("not a disc: {other:?}"),
        })
        .collect()
}

#[test]
fn a_removed_via_ring_leaves_the_barrel_and_the_full_pieces_keep_the_ring() {
    // Diameter 0.6 mm, drill 0.3 mm (the fixture's half).
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.removed_rings = removed(&["Inner1Copper", "Inner2Copper"]);
    let pieces = via_pieces(&v).expect("pieces");
    for layer in [inner(1), inner(2)] {
        assert_eq!(radii_on(&pieces, layer), vec![15 * MM / 100], "the barrel");
    }
    assert_eq!(radii_on(&pieces, CopperLayer::Top), vec![3 * MM / 10]);
    assert_eq!(radii_on(&pieces, inner(3)), vec![3 * MM / 10], "not named");
    let full = via_pieces_full(&v).expect("pieces");
    assert_eq!(radii_on(&full, inner(1)), vec![3 * MM / 10], "every ring");
}

#[test]
fn per_layer_sizes_and_removed_rings_combine() {
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: 0.6,
        middle: 0.5,
        bottom: 0.6,
    });
    v.removed_rings = removed(&["Inner1Copper"]);
    let pieces = via_pieces(&v).expect("pieces");
    assert_eq!(pieces.len(), 3, "outer and inner sizes, and the barrel");
    assert_eq!(radii_on(&pieces, inner(1)), vec![15 * MM / 100]);
    assert_eq!(radii_on(&pieces, inner(2)), vec![25 * MM / 100]);
}

#[test]
fn a_via_with_every_ring_removed_keeps_only_its_barrel() {
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.via_type = signex_types::pcb::ViaType::Blind;
    v.layers = removed(&["TopCopper", "Inner1Copper"]);
    v.removed_rings = removed(&["TopCopper", "Inner1Copper"]);
    let pieces = via_pieces(&v).expect("pieces");
    assert_eq!(pieces.len(), 1);
    assert_eq!(radii_on(&pieces, CopperLayer::Top), vec![15 * MM / 100]);
    assert!(radii_on(&pieces, inner(2)).is_empty(), "outside its span");
}

/// A stale token (outside the item's span, or on a surface pad) changes no
/// copper.
#[test]
fn a_stale_token_takes_no_effect_on_the_copper() {
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.via_type = signex_types::pcb::ViaType::Blind;
    v.layers = removed(&["TopCopper", "Inner1Copper"]);
    v.removed_rings = removed(&["Inner2Copper", "Inner9Copper"]);
    assert_eq!(via_pieces(&v), via_pieces_full(&v));
    let mut part = pad_part(10, (0.0, 0.0), 1.6, 1);
    part.pads[0].removed_rings = removed(&["TopCopper"]);
    let (fp, pad) = (&part, &part.pads[0]);
    assert_eq!(pad_pieces(fp, pad), pad_pieces_full(fp, pad));
    assert_eq!(
        radii_on(&pad_pieces(fp, pad).expect("pieces"), CopperLayer::Top),
        vec![8 * MM / 10]
    );
}

#[test]
fn a_removed_through_hole_pad_ring_leaves_the_barrel() {
    let mut part = pad_part(10, (0.0, 0.0), 1.6, 1);
    let pad = &mut part.pads[0];
    pad.pad_type = PadType::Thru;
    pad.drill = Some(DrillDef {
        diameter: 0.8,
        shape: String::new(),
        slot: None,
    });
    pad.removed_rings = removed(&["Inner2Copper"]);
    let (fp, pad) = (&part, &part.pads[0]);
    let pieces = pad_pieces(fp, pad).expect("pieces");
    assert_eq!(radii_on(&pieces, inner(2)), vec![4 * MM / 10], "the barrel");
    assert_eq!(radii_on(&pieces, inner(1)), vec![8 * MM / 10], "the pad");
    let full = pad_pieces_full(fp, pad).expect("pieces");
    assert_eq!(radii_on(&full, inner(2)), vec![8 * MM / 10]);
}

/// A net-1 via at the origin (ring 0.3 mm, barrel 0.15 mm) with a track
/// on Inner 1 that meets its ring but not its barrel, a net-1 track
/// passing 3 mm off on Inner 2, a net-2 track over it on Inner 3 and a
/// net-1 zone outline round it on the bottom.
#[test]
fn contact_layers_name_the_layers_its_net_touches_on_every_ring() {
    let mut board = empty_board();
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.removed_rings = removed(&["Inner1Copper"]);
    board.vias.push(v);
    let mut on_ring = track(2, (0.3, 0.0), (5.0, 0.0), 1);
    on_ring.layer = "Inner1Copper".into();
    let mut passing = track(3, (-5.0, 3.0), (5.0, 3.0), 1);
    passing.layer = "Inner2Copper".into();
    let mut other_net = track(4, (-5.0, 0.0), (5.0, 0.0), 2);
    other_net.layer = "Inner3Copper".into();
    board.segments = vec![on_ring, passing, other_net];
    let mut plane = zone(5, 1, "solid", (-2.0, -2.0, 2.0, 2.0));
    plane.layer = "BottomCopper".into();
    board.zones.push(plane);
    let nets = BTreeSet::from([1, 2]);
    let all = net_graph_all_rings(&board, &nets).expect("a graph");
    let at = all
        .index_of(ItemRef::Via(Uuid::from_u128(1)))
        .expect("the via");
    assert_eq!(
        all.contact_layers(at),
        bit(inner(1)) | bit(CopperLayer::Bottom)
    );
    let kept = net_graph(&board, &nets).expect("a graph");
    let at = kept
        .index_of(ItemRef::Via(Uuid::from_u128(1)))
        .expect("the via");
    assert_eq!(
        kept.contact_layers(at),
        bit(CopperLayer::Bottom),
        "the barrel alone does not reach the track"
    );
}
