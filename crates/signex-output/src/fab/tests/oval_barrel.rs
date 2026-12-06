//! #3499: an older `oval` drill (no exact slot) is one hole everywhere:
//! the drill file cuts a slot along the pad's longer side, and the plated
//! barrel a removed ring leaves is that same slot, never a disc. The
//! Gerber layer of the removed ring has no flash for the pad.

use pcb_geom::{PointNm, Shape, layer_bit, pad_pieces, pieces_on};
use signex_types::pcb::{DrillDef, LayerDef, PadShape, PcbBoard};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};

use super::fixture::{fixture_board, p};
use crate::fab::FabExtras;
use crate::fab::collect;
use crate::fab::drill::collect_holes;
use crate::fab::frame::FabFrame;
use crate::fab::layers::{CopperStack, FabLayer};
use crate::fab::marks::Mark;
use crate::fab::notes::Tally;

fn inner(id: u8) -> LayerDef {
    LayerDef {
        id,
        name: format!("Inner{id}Copper"),
        layer_type: "signal".into(),
        display_name: String::new(),
    }
}

fn inner1() -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(1).expect("inner"))
}

/// The fixture on four layers, its pin J1 a 2.0 x 1.2 mm oval with an
/// older 0.8 mm `oval` drill and its Inner 1 ring removed.
fn oval_pin() -> PcbBoard {
    let mut board = fixture_board();
    board.layers.extend([inner(1), inner(2)]);
    let pin = &mut board.footprints[1].pads[0];
    pin.shape = PadShape::Oval;
    pin.size = p(2.0, 1.2);
    pin.drill = Some(DrillDef {
        diameter: 0.8,
        shape: "oval".into(),
        slot: None,
    });
    pin.removed_rings = vec!["Inner1Copper".into()];
    board
}

fn stack(board: &PcbBoard) -> CopperStack {
    let extras = FabExtras::default();
    CopperStack::of(board, collect::used_copper(board, &extras).into_iter())
}

#[test]
fn the_drill_files_slot_is_the_barrel_the_copper_and_pours_read() {
    let board = oval_pin();
    let (footprint, pin) = (&board.footprints[1], &board.footprints[1].pads[0]);
    let pieces = pad_pieces(footprint, pin).expect("pieces");
    let barrel: Vec<Shape> = pieces_on(pieces, 1 << layer_bit(inner1())).collect();
    let [Shape::Capsule { a, b, radius }] = barrel.as_slice() else {
        panic!("the barrel is the oval drill's slot, not a disc: {barrel:?}");
    };
    // Along the pad's 2.0 mm side: (2.0 - 1.2) / 2 = 0.4 mm each way.
    assert_eq!((b.x - a.x).abs(), 800_000);
    assert_eq!(a.y, b.y);

    let mut skipped = 0;
    let holes = collect_holes(&board, &stack(&board), &mut skipped);
    assert_eq!(skipped, 0);
    let frame = FabFrame::of(&board);
    let slot = holes
        .iter()
        .find(|h| h.slot_to.is_some() && h.plated)
        .expect("the pin's slot");
    let ends = [Some(slot.at), slot.slot_to];
    let barrel_ends = [Some(frame.point(*a)), Some(frame.point(*b))];
    assert!(
        ends == barrel_ends || ends == [barrel_ends[1], barrel_ends[0]],
        "{ends:?} against {barrel_ends:?}"
    );
    assert_eq!(slot.diameter, 2 * radius);
}

#[test]
fn the_removed_rings_gerber_layer_has_no_flash_for_the_pad() {
    let board = oval_pin();
    let stack = stack(&board);
    let mut tally = Tally::default();
    let images = collect::collect(&board, &FabExtras::default(), &stack, &mut tally);
    let frame = FabFrame::of(&board);
    let centre = PointNm::from_mm(p(10.0, 8.0), "J1").expect("a point");
    let at_pin = |layer: CopperLayer| {
        images
            .get(&FabLayer::Copper(layer))
            .into_iter()
            .flatten()
            .any(|m| matches!(m, Mark::Flash { at, .. } if *at == frame.point(centre)))
    };
    assert!(!at_pin(inner1()), "no flash where the ring was removed");
    let inner2 = CopperLayer::Inner(InnerCopper::new(2).expect("inner"));
    assert!(at_pin(inner2), "the kept ring is flashed");
}
