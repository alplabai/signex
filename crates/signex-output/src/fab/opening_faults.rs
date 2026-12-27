//! Pads whose mask or paste opening cannot be built (#4328): a trapezoid
//! whose expansion shrinks it past what its edge delta allows, from values
//! a board file can hold. The images would have to leave the opening out,
//! so the set refuses the board and names each opening
//! (`FabError::OpeningsUnbuildable`), as #4288 does for a pad whose copper
//! cannot be built. The copper itself is never left out.

use signex_types::pcb::{Footprint, Pad, PcbBoard};
use signex_types::pcb_layer::{BoardSide, CopperLayer};
use signex_types::pcb_pad_mask::MaskKind;
use signex_types::pcb_pad_shape::{PadShapeFault, pad_shape_fault};
use uuid::Uuid;

use super::collect::pad_mask_openings;
use super::layers::{FabLayer, Face};

/// A pad's mask or paste opening that cannot be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnbuildableOpening {
    pub pad: Uuid,
    /// Its footprint's designator, or the footprint's id when it has none;
    /// `None` for a free pad (#2373).
    pub designator: Option<String>,
    /// The pad's number as the board holds it; it may be empty.
    pub number: String,
    /// The solder mask's opening or the paste stencil's.
    pub kind: MaskKind,
    pub side: BoardSide,
    pub fault: PadShapeFault,
}

/// Each opening of `board` that the images flash and that cannot be built,
/// on a pad whose copper can: the footprints' pads in board order, then the
/// free pads. An opening is judged at its size on its own face, as the
/// image flashes it; the inner sizes no opening flashes on are not read.
pub(crate) fn opening_faults(board: &PcbBoard) -> Vec<UnbuildableOpening> {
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
            for (layer, opening) in pad_mask_openings(board, footprint, pad) {
                let (kind, face) = match layer {
                    FabLayer::Paste(face) => (MaskKind::Paste, face),
                    FabLayer::Mask(face) => (MaskKind::Solder, face),
                    _ => continue,
                };
                let (side, copper) = match face {
                    Face::Top => (BoardSide::Top, CopperLayer::Top),
                    Face::Bottom => (BoardSide::Bottom, CopperLayer::Bottom),
                };
                let flashed = Pad {
                    layer_sizes: None,
                    ..opening.sized_on(copper)
                };
                let Some(fault) = pad_shape_fault(&flashed) else {
                    continue;
                };
                let found = UnbuildableOpening {
                    pad: pad.uuid,
                    designator: designator.clone(),
                    number: pad.number.clone(),
                    kind,
                    side,
                    fault,
                };
                if !out.contains(&found) {
                    out.push(found);
                }
            }
        }
    }
    out
}
