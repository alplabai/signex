//! A via's solder mask opening on an outer face (#4469): the one rule the
//! mask images, the test netlist, the 3D view, the design rule check and
//! its mask fixes read. A via is covered on a side unless that side is
//! marked open. Rules: `docs/FABRICATION_OUTPUTS.md`, "Via mask openings".

use signex_types::pcb::{PcbBoard, Point, Via};
use signex_types::pcb_layer::CopperLayer;

use crate::copper::{layer_bit, via_layers, via_removed_layers};

/// One via's mask opening on one face, in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViaMaskOpening {
    /// What the expansion grows: the via's diameter on the face, or its
    /// drill.
    pub base_mm: f64,
    /// The opening's diameter.
    pub diameter_mm: f64,
}

impl ViaMaskOpening {
    /// How far each edge of the opening lies past its base.
    pub fn edge_growth_mm(self) -> f64 {
        (self.diameter_mm - self.base_mm) / 2.0
    }
}

/// `via`'s solder mask opening on the outer copper `face` of `board`, or
/// `None` where it has none: the side is not marked open, the via does
/// not reach that copper (a blind or buried via), `face` is inner copper,
/// or the expansion shrinks the opening to nothing. The base is the via's
/// diameter on `face` (#2401), or its drill with From Hole Edge or where
/// the ring there was removed (#3499). It grows on every edge by the
/// side's own expansion, else the board's mask rule, as a pad's does
/// ([`PcbBoard::via_mask_value`]).
pub fn via_mask_opening(board: &PcbBoard, via: &Via, face: CopperLayer) -> Option<ViaMaskOpening> {
    let side = match face {
        CopperLayer::Top => via.attributes.top,
        CopperLayer::Bottom => via.attributes.bottom,
        CopperLayer::Inner(_) => return None,
    };
    let bit = 1u32 << layer_bit(face);
    if !side.is_open() || via_layers(via) & bit == 0 {
        return None;
    }
    let base_mm = if via.attributes.from_hole_edge || via_removed_layers(via) & bit != 0 {
        via.drill
    } else {
        via.diameter_on(face)
    };
    let opening = (board.via_mask_value(side)).opens(Point::new(base_mm, base_mm))?;
    Some(ViaMaskOpening {
        base_mm,
        diameter_mm: opening.x,
    })
}

#[cfg(test)]
#[path = "via_opening_tests.rs"]
mod tests;
