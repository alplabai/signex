//! #3499: a via's or pad's copper leaves out the rings Remove Unused Pad
//! Shapes took off; the full pieces, which decide whether a ring is used,
//! keep every one.

use std::collections::BTreeSet;

use signex_types::pcb::{DrillDef, LayerSizes, PadType};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use uuid::Uuid;

use super::*;
use crate::net_graph::{net_graph, net_graph_all_rings};
use crate::tool_fixture::{empty_board, pad_part, track, via, zone};

fn bit(layer: CopperLayer) -> u32 {
    1 << layer_bit(layer)
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("an inner layer"))
}

fn layers_of(pieces: &[(u32, Shape)]) -> u32 {
    pieces.iter().fold(0, |mask, (layers, _)| mask | layers)
}

fn removed(tokens: &[&str]) -> Vec<String> {
    tokens.iter().map(|t| t.to_string()).collect()
}

#[test]
fn a_vias_pieces_drop_its_removed_rings_and_its_full_pieces_keep_them() {
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.removed_rings = removed(&["Inner1Copper", "Inner2Copper"]);
    let kept = layers_of(&via_pieces(&v).expect("pieces"));
    assert_eq!(kept & (bit(inner(1)) | bit(inner(2))), 0, "rings removed");
    assert_ne!(kept & bit(CopperLayer::Top), 0, "the top ring stays");
    assert_ne!(kept & bit(inner(3)), 0, "a ring not named stays");
    let full = layers_of(&via_pieces_full(&v).expect("pieces"));
    assert_eq!(full, u32::MAX, "every ring");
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
    assert_eq!(pieces.len(), 2, "outer and inner sizes");
    assert_eq!(layers_of(&pieces) & bit(inner(1)), 0);
    assert_ne!(layers_of(&pieces) & bit(inner(2)), 0);
}

#[test]
fn a_via_with_every_ring_removed_has_no_copper() {
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.via_type = signex_types::pcb::ViaType::Blind;
    v.layers = removed(&["TopCopper", "Inner1Copper"]);
    v.removed_rings = removed(&["TopCopper", "Inner1Copper"]);
    assert!(via_pieces(&v).expect("pieces").is_empty());
    assert!(!via_pieces_full(&v).expect("pieces").is_empty());
}

#[test]
fn a_through_hole_pads_pieces_drop_its_removed_rings() {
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
    let kept = layers_of(&pad_pieces(fp, pad).expect("pieces"));
    assert_eq!(kept & bit(inner(2)), 0);
    assert_ne!(kept & bit(inner(1)), 0);
    assert_eq!(
        layers_of(&pad_pieces_full(fp, pad).expect("pieces")),
        u32::MAX
    );
}

/// A net-1 via at the origin with a track ending on it on Inner 1, a
/// net-1 track passing 3 mm off on Inner 2, a net-2 track over it on
/// Inner 3 and a net-1 zone outline round it on the bottom.
#[test]
fn contact_layers_name_the_layers_its_net_touches_on_every_ring() {
    let mut board = empty_board();
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.removed_rings = removed(&["Inner1Copper"]);
    board.vias.push(v);
    let mut on_ring = track(2, (0.0, 0.0), (5.0, 0.0), 1);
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
        "the removed ring touches nothing"
    );
}
