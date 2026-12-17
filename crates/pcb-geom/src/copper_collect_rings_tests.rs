//! #3499: the netted copper list the ratsnest and the design rule check
//! read holds a via's or pad's bare barrel where its ring was removed, one
//! item per piece, the pad centre on one of them.

use signex_types::pcb::{DrillDef, PadType};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use uuid::Uuid;

use super::*;
use crate::ratsnest::ratsnest;
use crate::tool_fixture::{MM, empty_board, pad_part, track, via};

fn inner1() -> u32 {
    1 << layer_bit(CopperLayer::Inner(InnerCopper::new(1).expect("inner")))
}

/// The radius of each disc `items` has on `layer`.
fn radii_on(items: &[CopperItem], layer: u32) -> Vec<i64> {
    items
        .iter()
        .filter(|c| c.layers & layer != 0)
        .map(|c| match c.shape {
            Shape::Disc { radius, .. } => radius,
            ref other => panic!("not a disc: {other:?}"),
        })
        .collect()
}

#[test]
fn the_copper_list_holds_the_bare_barrel_on_a_removed_layer() {
    let mut board = empty_board();
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    v.removed_rings = vec!["Inner1Copper".into()];
    board.vias.push(v);
    let items = collect_copper(&board);
    assert!(
        items
            .iter()
            .all(|c| c.item == ItemRef::Via(Uuid::from_u128(1)))
    );
    assert_eq!(
        radii_on(&items, inner1()),
        vec![15 * MM / 100],
        "the barrel"
    );
    let top = 1 << layer_bit(CopperLayer::Top);
    assert_eq!(radii_on(&items, top), vec![3 * MM / 10], "the ring");
    assert_eq!(
        net_at(&board, PointNm::new(25 * MM / 100, 0), inner1()),
        None
    );
    assert_eq!(net_at(&board, PointNm::new(25 * MM / 100, 0), top), Some(1));
}

/// A through pad with Inner 1 removed is two items, its centre on one.
#[test]
fn a_pad_split_by_a_removed_ring_ends_ratsnest_lines_once() {
    let mut board = empty_board();
    let mut part = pad_part(10, (5.0, 0.0), 1.6, 1);
    part.pads[0].pad_type = PadType::Thru;
    part.pads[0].drill = Some(DrillDef {
        diameter: 0.8,
        shape: String::new(),
        slot: None,
    });
    part.pads[0].removed_rings = vec!["Inner1Copper".into()];
    board.footprints.push(part);
    let items = collect_copper(&board);
    assert_eq!(items.len(), 2);
    assert_eq!(items.iter().filter(|c| c.pad_center.is_some()).count(), 1);
}

/// Two net-1 parts: a surface pad joined to a via on top, and a through
/// pad joined on Inner 1 by a track that meets the via's old ring but not
/// its barrel.
fn joined_on_inner1(removed: bool) -> PcbBoard {
    let mut board = empty_board();
    let mut v = via(1, (0.0, 0.0), 0.6, 1);
    if removed {
        v.removed_rings = vec!["Inner1Copper".into()];
    }
    board.vias.push(v);
    let smd = pad_part(10, (-5.0, 0.0), 1.0, 1);
    let mut thru = pad_part(20, (5.0, 0.0), 1.6, 1);
    thru.pads[0].pad_type = PadType::Thru;
    thru.pads[0].drill = Some(DrillDef {
        diameter: 0.8,
        shape: String::new(),
        slot: None,
    });
    board.footprints = vec![smd, thru];
    // Width 0.25 mm: from 0.3 mm out it reaches 0.175 mm from the centre,
    // inside the 0.3 mm ring, outside the 0.15 mm barrel.
    let mut inner = track(31, (0.3, 0.0), (5.0, 0.0), 1);
    inner.layer = "Inner1Copper".into();
    board.segments = vec![track(30, (-5.0, 0.0), (0.0, 0.0), 1), inner];
    board
}

#[test]
fn copper_that_touched_only_the_removed_ring_is_not_joined_through_it() {
    assert!(
        ratsnest(&joined_on_inner1(false)).is_empty(),
        "the ring joins"
    );
    let lines = ratsnest(&joined_on_inner1(true));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].net, 1);
}
