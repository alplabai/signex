//! #4328: a trapezoid pad whose paste opening cannot be built (a negative
//! expansion shrinks it past what its edge delta allows) keeps its copper,
//! and the set refuses the opening, naming the pad. Before, the images
//! dropped the whole pad, copper included, and only counted one item
//! skipped.

use signex_types::pcb::{PadShape, PadType, PcbBoard};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_pad_shape::PadShapeFault;
use uuid::Uuid;

use super::fixture::{fixture_board, p, pad};
use super::{FabError, FabExtras, FabOptions};
use crate::fab::collect;
use crate::fab::layers::{CopperStack, FabLayer};
use crate::fab::marks::Mark;
use crate::fab::notes::Tally;
use crate::fab::{UnbuildablePad, generate};

const PAD: u128 = 4328;

/// The fixture with R1 given pad 3: a 1.0 x 1.2 mm trapezoid whose narrow
/// edge is 0.1 mm (delta 1.8 mm), its own paste expansion `paste_mm`.
fn with_trapezoid(paste_mm: f64) -> PcbBoard {
    let mut board = fixture_board();
    let mut trapezoid = pad(
        "3",
        PadType::Smd,
        PadShape::Trapezoid,
        p(3.0, 0.0),
        p(1.0, 1.2),
        &["TopCopper", "TopSolderMask", "TopPaste"],
    );
    trapezoid.uuid = Uuid::from_u128(PAD);
    trapezoid.trapezoid_delta = p(1.8, 0.0);
    trapezoid.mask.paste = Some(MaskValue::Length { mm: paste_mm });
    let r1 = (board.footprints.iter_mut())
        .find(|f| f.reference == "R1")
        .expect("R1");
    r1.pads.push(trapezoid);
    board
}

/// The flashes on the top copper image, and the items skipped.
fn top_copper_flashes(board: &PcbBoard) -> (usize, usize) {
    let extras = FabExtras::default();
    let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
    let mut tally = Tally::default();
    let images = collect::collect(board, &extras, &stack, &mut tally);
    let flashes = (images.get(&FabLayer::Copper(CopperLayer::Top)).into_iter())
        .flatten()
        .filter(|mark| matches!(mark, Mark::Flash { .. }))
        .count();
    (flashes, tally.skipped)
}

#[test]
fn a_paste_opening_that_cannot_be_built_keeps_the_copper_and_is_named() {
    let buildable = with_trapezoid(0.0);
    let shrunk = with_trapezoid(-0.05);
    // The copper is flashed with or without its paste opening.
    let (want, _) = top_copper_flashes(&buildable);
    assert_eq!(top_copper_flashes(&shrunk).0, want);
    // The opening that cannot be built refuses the set, naming the pad.
    let refused = generate(
        &shrunk,
        &FabExtras::of_board(&shrunk),
        &FabOptions::all("fab"),
    );
    let named = UnbuildablePad {
        pad: Uuid::from_u128(PAD),
        designator: Some("R1".into()),
        number: "3".into(),
        fault: PadShapeFault::DeltaTooWide,
    };
    assert_eq!(refused, Err(FabError::PadsUnbuildable(vec![named])));
    // The same pad with an opening it can build is no refusal.
    assert!(
        generate(
            &buildable,
            &FabExtras::of_board(&buildable),
            &FabOptions::all("fab")
        )
        .is_ok()
    );
}
