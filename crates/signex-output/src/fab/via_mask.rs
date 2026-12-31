//! A via's solder mask openings (#4469): a round opening on each outer side
//! the via reaches and is marked open on. A via with no mask settings is
//! covered on both sides and opens nothing. The mask images and the test
//! netlist read this one list.

use pcb_geom::{GeomError, layer_bit, mm_to_nm, via_layers, via_removed_layers};
use signex_types::pcb::{PcbBoard, Point, Via};
use signex_types::pcb_layer::CopperLayer;

use super::layers::Face;

/// Each side `via` opens the mask on, top first, with the opening's
/// diameter in nm. The opening is the via's diameter on that outer copper
/// (#2401), or its drill with `from_hole_edge` or where the ring was removed
/// (#3499, as the design rule check measures), grown on every edge by the
/// side's expansion: its own, else the board's rule, as a pad's
/// ([`PcbBoard::via_mask_value`]). A side the via does not reach (a blind or
/// buried via) or an expansion that shrinks the opening to nothing opens
/// nothing.
pub(crate) fn via_mask_openings(
    board: &PcbBoard,
    via: &Via,
) -> Result<Vec<(Face, i64)>, GeomError> {
    let reach = via_layers(via);
    let removed = via_removed_layers(via);
    let sides = [
        (Face::Top, CopperLayer::Top, via.attributes.top),
        (Face::Bottom, CopperLayer::Bottom, via.attributes.bottom),
    ];
    let mut openings = Vec::new();
    for (face, copper, side) in sides {
        let bit = 1u32 << layer_bit(copper);
        if !side.is_open() || reach & bit == 0 {
            continue;
        }
        let base = if via.attributes.from_hole_edge || removed & bit != 0 {
            via.drill
        } else {
            via.diameter_on(copper)
        };
        let value = board.via_mask_value(side);
        let Some(opening) = value.opens(Point::new(base, base)) else {
            continue;
        };
        openings.push((face, mm_to_nm(opening.x, "via mask opening")?.abs()));
    }
    Ok(openings)
}
