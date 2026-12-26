//! Pads whose mask or paste opening cannot be built (#4328): a trapezoid
//! whose expansion shrinks it past what its edge delta allows, from values
//! a board file can hold. The images would have to leave the opening out,
//! so the set refuses the board and names the pad, as #4288 does for a pad
//! whose copper cannot be built. The copper itself is never left out.

use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_pad_shape::pad_shape_fault;

use super::UnbuildablePad;
use super::collect::pad_mask_openings;

/// Each pad of `board` whose copper can be built but one of whose openings
/// (the ones the images flash, `pad_mask_openings`) cannot: the
/// footprints' pads in board order, then the free pads, each once with
/// its first opening's fault.
pub(crate) fn opening_faults(board: &PcbBoard) -> Vec<UnbuildablePad> {
    let free = Footprint {
        pads: board.free.pads.clone(),
        ..signex_types::pcb_free::free_pad_frame()
    };
    let footprints = (board.footprints.iter())
        .map(|footprint| {
            let designator = match footprint.reference.trim() {
                "" => footprint.uuid.to_string(),
                named => named.to_string(),
            };
            (footprint, Some(designator))
        })
        .chain(std::iter::once((&free, None)));
    let mut out = Vec::new();
    for (footprint, designator) in footprints {
        for pad in &footprint.pads {
            if pad_shape_fault(pad).is_some() {
                // Its copper refuses already (`signex_drc::unbuildable_pads`).
                continue;
            }
            let fault = (pad_mask_openings(board, footprint, pad).iter())
                .find_map(|(_, opening)| pad_shape_fault(opening));
            if let Some(fault) = fault {
                out.push(UnbuildablePad {
                    pad: pad.uuid,
                    designator: designator.clone(),
                    number: pad.number.clone(),
                    fault,
                });
            }
        }
    }
    out
}
