//! #4328: a trapezoid pad whose paste opening cannot be built (a negative
//! expansion shrinks it past what its edge delta allows) keeps its copper,
//! and the set refuses the opening with a message of its own, naming the
//! pad and the opening. Before, the images dropped the whole pad, copper
//! included, and only counted one item skipped.

use signex_i18n_ids::ids;
use signex_types::pcb::{LayerSizes, PadShape, PadType, PcbBoard};
use signex_types::pcb_layer::{BoardSide, CopperLayer};
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
use signex_types::pcb_pad_shape::PadShapeFault;
use uuid::Uuid;

use super::fixture::{drilled, fixture_board, p, pad};
use super::{FabError, FabExtras, FabOptions};
use crate::fab::collect;
use crate::fab::layers::{CopperStack, FabLayer};
use crate::fab::marks::Mark;
use crate::fab::notes::Tally;
use crate::fab::{UnbuildableOpening, generate, refused_message};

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

/// The pins of the flashes on the top copper image, in image order.
fn top_copper_pins(board: &PcbBoard) -> Vec<Option<(String, String)>> {
    let extras = FabExtras::default();
    let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
    let mut tally = Tally::default();
    let images = collect::collect(board, &extras, &stack, &mut tally);
    (images.get(&FabLayer::Copper(CopperLayer::Top)).into_iter())
        .flatten()
        .filter_map(|mark| match mark {
            Mark::Flash { attributes, .. } => Some(attributes.pin.clone()),
            _ => None,
        })
        .collect()
}

fn generated(board: &PcbBoard) -> Result<super::FabSet, FabError> {
    generate(board, &FabExtras::of_board(board), &FabOptions::all("fab"))
}

#[test]
fn a_paste_opening_that_cannot_be_built_keeps_the_copper_and_is_named() {
    let buildable = with_trapezoid(0.0);
    let shrunk = with_trapezoid(-0.05);
    // The copper is flashed with or without its paste opening, pad 3 of R1
    // among the flashes.
    let pins = top_copper_pins(&shrunk);
    assert_eq!(pins.len(), top_copper_pins(&buildable).len());
    assert!(pins.contains(&Some(("R1".into(), "3".into()))), "{pins:?}");
    // The opening that cannot be built refuses the set with its own
    // message, naming the opening and its pad.
    let refused = generated(&shrunk);
    let named = UnbuildableOpening {
        pad: Uuid::from_u128(PAD),
        designator: Some("R1".into()),
        number: "3".into(),
        kind: MaskKind::Paste,
        side: BoardSide::Top,
        fault: PadShapeFault::DeltaTooWide,
    };
    assert_eq!(refused, Err(FabError::OpeningsUnbuildable(vec![named])));
    let message = refused_message(&refused.expect_err("refused"));
    assert_eq!(message.id(), ids::FAB_OUTPUTS_OPENINGS_UNBUILDABLE);
    // The same pad with an opening it can build is no refusal.
    assert!(generated(&buildable).is_ok());
}

/// A through-hole trapezoid with a narrower inner size and a negative mask
/// expansion: the shrunk inner size would not build, but no opening is
/// flashed there, so the set is not refused.
#[test]
fn an_inner_size_no_opening_flashes_on_refuses_nothing() {
    let mut board = fixture_board();
    let mut tht = drilled(
        pad(
            "3",
            PadType::Thru,
            PadShape::Trapezoid,
            p(3.0, 0.0),
            p(1.0, 1.2),
            &[
                "TopCopper",
                "BottomCopper",
                "TopSolderMask",
                "BottomSolderMask",
            ],
        ),
        0.2,
        "circle",
    );
    tht.uuid = Uuid::from_u128(PAD);
    tht.trapezoid_delta = p(0.5, 0.0);
    tht.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: p(1.0, 1.2),
        middle: p(0.3, 1.2),
        bottom: p(1.0, 1.2),
    });
    tht.mask.solder = Some(MaskValue::Length { mm: -0.05 });
    let r1 = (board.footprints.iter_mut())
        .find(|f| f.reference == "R1")
        .expect("R1");
    r1.pads.push(tht);
    let refused = generated(&board);
    assert!(
        !matches!(refused, Err(FabError::OpeningsUnbuildable(_))),
        "{refused:?}"
    );
}
