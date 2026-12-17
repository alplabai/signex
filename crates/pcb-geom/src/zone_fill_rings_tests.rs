//! #3499: a pour of another net keeps its clearance from the bare barrel a
//! removed ring leaves, and fills where the old ring was.

use signex_types::pcb::Point;
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::zone_pour::POUR_FILL;

use super::*;
use crate::copper::{layer_bit, pieces_on, via_pieces_full};
use crate::shape::Shape;
use crate::tool_fixture::{MM, empty_board, via, zone};

/// A GND (net 1) pour on Inner 1 over (-5,-5)..(5,5), clearance 0.1 mm,
/// round a VCC (net 2) via at the origin: ring 0.3 mm, barrel 0.15 mm.
fn board(removed: bool) -> PcbBoard {
    let mut board = empty_board();
    let mut v = via(1, (0.0, 0.0), 0.6, 2);
    if removed {
        v.removed_rings = vec!["Inner1Copper".into()];
    }
    board.vias.push(v);
    let mut pour = zone(2, 1, POUR_FILL, (-5.0, -5.0, 5.0, 5.0));
    pour.layer = "Inner1Copper".into();
    pour.clearance = 0.1;
    board.zones.push(pour);
    board
}

fn filled_at(board: &PcbBoard, at: PointNm) -> bool {
    zone_fills(board)
        .of(0)
        .expect("the pour is filled")
        .pieces
        .iter()
        .any(|piece| piece.contains_point(at))
}

fn at(x_mm: f64) -> PointNm {
    PointNm::from_mm(Point::new(x_mm, 0.0), "at").expect("a point")
}

#[test]
fn an_other_net_pour_keeps_clear_of_a_bare_barrel_and_fills_the_old_ring() {
    let bare = board(true);
    // Barrel edge 0.15 mm, clearance 0.1 mm: nothing inside 0.25 mm.
    for x in [0.0, 0.1, 0.15, 0.2, 0.24] {
        assert!(!filled_at(&bare, at(x)), "filled {x} mm from the barrel");
    }
    // 0.28 mm out is copper of the pour ...
    let near = at(0.28);
    assert!(filled_at(&bare, near), "the pour reaches the old ring");
    // ... and inside the ring the via had there: had the old pad been
    // kept (or flashed), it would short the pour.
    let full = via_pieces_full(&bare.vias[0]).expect("pieces");
    let inner1 = CopperLayer::Inner(InnerCopper::new(1).expect("an inner layer"));
    let old_ring: Vec<Shape> = pieces_on(full, 1 << layer_bit(inner1)).collect();
    assert!(
        old_ring.iter().any(|ring| ring.contains(near, 0)),
        "the old ring overlaps the pour"
    );
    assert_eq!(
        old_ring
            .iter()
            .map(|s| match s {
                Shape::Disc { radius, .. } => *radius,
                _ => 0,
            })
            .collect::<Vec<_>>(),
        vec![3 * MM / 10]
    );
}

/// A 2.0 x 1.2 mm through pad with an older 0.8 mm `oval` drill (no exact
/// slot), net 2, its Inner 1 ring removed, under the same net-1 pour. The
/// drill cuts a slot along the pad's long side, x from -0.8 to 0.8 mm;
/// a disc of the drill would end at 0.4 mm and let the pour flood into the
/// plated slot wall.
#[test]
fn an_other_net_pour_keeps_clear_of_an_oval_drills_slot_tips() {
    use signex_types::pcb::{DrillDef, PadShape, PadType};
    let mut b = empty_board();
    let mut part = crate::tool_fixture::pad_part(10, (0.0, 0.0), 1.0, 2);
    let pad = &mut part.pads[0];
    pad.pad_type = PadType::Thru;
    pad.shape = PadShape::Oval;
    pad.size = Point::new(2.0, 1.2);
    pad.drill = Some(DrillDef {
        diameter: 0.8,
        shape: "oval".into(),
        slot: None,
    });
    pad.removed_rings = vec!["Inner1Copper".into()];
    b.footprints.push(part);
    let mut pour = zone(2, 1, POUR_FILL, (-5.0, -5.0, 5.0, 5.0));
    pour.layer = "Inner1Copper".into();
    pour.clearance = 0.1;
    b.zones.push(pour);
    // Tip 0.8 mm out, clearance 0.1 mm: nothing inside 0.9 mm on the axis.
    for x in [0.5, 0.6, 0.8, 0.85, -0.85] {
        assert!(!filled_at(&b, at(x)), "filled {x} mm along the slot");
    }
    assert!(filled_at(&b, at(0.95)), "past the tip's clearance");
    // Across the slot: 0.4 mm wall, so filled from 0.5 mm.
    let across = PointNm::from_mm(Point::new(0.0, 0.55), "at").expect("a point");
    assert!(filled_at(&b, across));
}

#[test]
fn with_the_ring_kept_the_pour_keeps_clear_of_the_ring() {
    let kept = board(false);
    assert!(!filled_at(&kept, at(0.28)), "inside the ring");
    assert!(!filled_at(&kept, at(0.38)), "inside the ring's clearance");
    assert!(filled_at(&kept, at(0.45)));
}
