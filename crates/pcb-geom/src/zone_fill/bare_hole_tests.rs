//! #4416: a pour clears an unplated hole that lists no copper layer by its
//! clearance, on every copper layer; a plated hole is unchanged.

use signex_types::pcb::{DrillDef, PadType, PcbBoard, Point, Zone};
use signex_types::pcb_drill_slot::DrillSlot;
use signex_types::zone_pour::POUR_FILL;

use crate::tool_fixture::{empty_board, pad_part, zone};
use crate::units::PointNm;
use crate::zone_fill::zone_fills;

/// A net-1 pour 0.2 mm clear over (0,0)..(10,10) on `layer`, and a part at
/// (5,5) whose one pad is a 1 mm drill of `kind`, listing `layers`.
fn board(layer: &str, kind: PadType, layers: &[&str], net: u32) -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(Zone {
        clearance: 0.2,
        layer: layer.into(),
        ..zone(1, 1, POUR_FILL, (0.0, 0.0, 10.0, 10.0))
    });
    let mut part = pad_part(10, (5.0, 5.0), 1.0, net);
    let pad = &mut part.pads[0];
    pad.pad_type = kind;
    pad.layers = layers.iter().map(|l| l.to_string()).collect();
    pad.drill = Some(DrillDef {
        diameter: 1.0,
        shape: String::new(),
        slot: None,
    });
    board.footprints.push(part);
    board
}

/// Whether the pour's fill holds copper at (x, y) mm.
fn copper_at(board: &PcbBoard, x: f64, y: f64) -> bool {
    let at = PointNm::from_mm(Point::new(x, y), "test").unwrap();
    zone_fills(board)
        .of(0)
        .expect("the pour is filled")
        .pieces
        .iter()
        .any(|piece| piece.contains_point(at))
}

/// The drill's edge is 0.5 mm from its centre, the clearance ends 0.7 mm
/// out: bare at the centre and 0.65 mm out, copper 0.8 mm out. Before
/// #4416 the pour ran over the hole on every layer but the part's own side.
#[test]
fn a_pour_clears_a_bare_unplated_hole_by_its_clearance_on_every_layer() {
    for layer in ["TopCopper", "Inner1Copper", "BottomCopper"] {
        let board = board(layer, PadType::NpThru, &[], 0);
        assert!(!copper_at(&board, 5.0, 5.0), "{layer}: over the hole");
        assert!(!copper_at(&board, 5.65, 5.0), "{layer}: in the clearance");
        assert!(copper_at(&board, 5.8, 5.0), "{layer}: past the clearance");
    }
}

/// A mounting hole on the pour's own net (a GND hole under a GND pour) is
/// still cleared: a hole is no copper for the pour to join.
#[test]
fn a_bare_hole_of_the_pours_net_is_still_cleared() {
    for layer in ["TopCopper", "BottomCopper"] {
        let board = board(layer, PadType::NpThru, &[], 1);
        assert!(!copper_at(&board, 5.0, 5.0), "{layer}: over the hole");
        assert!(!copper_at(&board, 5.65, 5.0), "{layer}: in the clearance");
        assert!(copper_at(&board, 5.8, 5.0), "{layer}: past the clearance");
    }
}

/// The part's own side still clears the bare hole's pad, wider than its
/// drill: a 2 mm pad (1.2 mm with its clearance) over a 1 mm drill (0.7
/// mm), so 1.1 mm out is bare on top and copper below.
#[test]
fn the_parts_side_still_clears_the_pad_of_a_bare_hole() {
    let wide = |layer: &str| {
        let mut board = board(layer, PadType::NpThru, &[], 0);
        board.footprints[0].pads[0].size = Point::new(2.0, 2.0);
        board
    };
    assert!(!copper_at(&wide("TopCopper"), 6.1, 5.0), "the pad's side");
    assert!(copper_at(&wide("BottomCopper"), 6.1, 5.0), "the drill only");
}

/// A slot cuts by its own shape, not by a disc of its width: a 3 mm slot
/// along x reaches 1.5 mm out, its clearance 1.7 mm. Read on the far side,
/// where the drill alone blocks.
#[test]
fn a_bare_slot_is_cleared_along_its_length() {
    let mut board = board("BottomCopper", PadType::NpThru, &[], 0);
    let pad = &mut board.footprints[0].pads[0];
    pad.size = Point::new(3.0, 1.0);
    pad.drill = Some(DrillDef {
        diameter: 1.0,
        shape: "oval".into(),
        slot: Some(DrillSlot {
            length: 3.0,
            rotation: 0.0,
        }),
    });
    assert!(!copper_at(&board, 6.6, 5.0), "along the slot");
    assert!(copper_at(&board, 6.8, 5.0), "past its end");
    assert!(copper_at(&board, 5.0, 5.8), "beside it");
}

/// An unplated hole that lists a copper layer is copper there, as before,
/// and a plated hole of the pour's net is joined: the pour runs over it.
#[test]
fn holes_with_copper_are_unchanged() {
    let listed = board("TopCopper", PadType::NpThru, &["TopCopper"], 0);
    assert!(!copper_at(&listed, 5.0, 5.0));
    assert!(copper_at(&listed, 5.8, 5.0));
    let plated = board(
        "TopCopper",
        PadType::Thru,
        &["TopCopper", "BottomCopper"],
        1,
    );
    assert!(
        copper_at(&plated, 5.0, 5.0),
        "a plated pad of the net is joined"
    );
}
