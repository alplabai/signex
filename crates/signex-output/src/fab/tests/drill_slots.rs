//! #3128: a pad's exact slot is routed between its own ends, as long as it
//! is stored and turned by its own rotation, not by the pad's size.

use signex_types::pcb::{DrillDef, PadShape, PadType};
use signex_types::pcb_drill_slot::DrillSlot;

use super::fixture::{fixture_board, footprint, p, pad};
use super::{file, generated};

#[test]
fn an_exact_slot_is_routed_between_its_own_ends() {
    let mut board = fixture_board();
    let mut slotted = pad(
        "1",
        PadType::Thru,
        PadShape::Oval,
        p(0.0, 0.0),
        p(3.0, 1.5),
        &[],
    );
    // Across the pad's long side, 2.4 mm end to end: the older oval rule
    // would route 2.5 mm along x instead.
    slotted.drill = Some(DrillDef {
        diameter: 1.0,
        shape: "oval".into(),
        slot: Some(DrillSlot {
            length: 2.4,
            rotation: 90.0,
        }),
    });
    board.footprints.push(footprint(
        80,
        "J3",
        p(2.0, 2.0),
        0.0,
        "TopCopper",
        vec![slotted],
    ));
    let set = generated(&board);
    let pth = file(&set, "fab-pth.drl").expect("plated file");
    assert!(pth.contains("X2.000Y-1.300G85X2.000Y-2.700\n"), "{pth}");
    assert!(!pth.contains("X1.250Y-2.000G85"), "{pth}");
}

#[test]
fn a_slot_as_long_as_its_drill_is_a_round_hole() {
    let mut board = fixture_board();
    let mut round = pad(
        "1",
        PadType::Thru,
        PadShape::Oval,
        p(0.0, 0.0),
        p(3.0, 1.5),
        &[],
    );
    round.drill = Some(DrillDef {
        diameter: 1.0,
        shape: "oval".into(),
        slot: Some(DrillSlot {
            length: 1.0,
            rotation: 0.0,
        }),
    });
    board.footprints.push(footprint(
        81,
        "J4",
        p(2.0, 2.0),
        0.0,
        "TopCopper",
        vec![round],
    ));
    let set = generated(&board);
    let pth = file(&set, "fab-pth.drl").expect("plated file");
    assert!(!pth.contains("G85"), "{pth}");
    assert!(pth.contains("X2.000Y-2.000\n"), "{pth}");
}
