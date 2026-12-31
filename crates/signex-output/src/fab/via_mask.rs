//! A via's solder mask openings in the fabrication frame (#4469): each
//! outer face [`pcb_geom::via_mask_opening`] opens, the one rule the design
//! rule check and the 3D view read too. A via with no mask settings is
//! covered on both sides and opens nothing. The mask images and the test
//! netlist read this one list.

use pcb_geom::{GeomError, mm_to_nm, via_mask_opening};
use signex_types::pcb::{PcbBoard, Via};
use signex_types::pcb_layer::CopperLayer;

use super::layers::Face;

/// Each face `via` opens the mask on, top first, with the opening's
/// diameter in nm.
pub(crate) fn via_mask_openings(
    board: &PcbBoard,
    via: &Via,
) -> Result<Vec<(Face, i64)>, GeomError> {
    let faces = [
        (Face::Top, CopperLayer::Top),
        (Face::Bottom, CopperLayer::Bottom),
    ];
    let mut openings = Vec::new();
    for (face, copper) in faces {
        if let Some(opening) = via_mask_opening(board, via, copper) {
            let diameter = mm_to_nm(opening.diameter_mm, "via mask opening")?;
            openings.push((face, diameter.abs()));
        }
    }
    Ok(openings)
}
