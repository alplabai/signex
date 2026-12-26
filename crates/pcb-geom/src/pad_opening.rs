//! A pad's solder mask and paste openings on an outer face (#4311): the
//! one rule the mask and paste images, the test netlist, the 3D view and
//! the design rule check read. Rules: `docs/PCB_TOOLS.md`, "Pad mask and
//! paste expansion".

use signex_types::pcb::{Pad, PadShape, PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_pad_mask::MaskKind;
use signex_types::pcb_pad_shape::outline_fault;

use crate::region::{Polygon, offset};
use crate::units::{PointNm, mm_to_nm};

/// `pad`'s `kind` openings on the outer copper `face`, each a pad drawn as
/// its copper is drawn; empty when the face has no opening.
///
/// A pad of a sized shape opens once, at its copper sizes grown by the
/// resolved expansion ([`PcbBoard::pad_opening_on`]). A custom pad's
/// opening is its outline offset by the expansion: grown corners are
/// rounded, as a pour's offset rounds them ([`offset`]). A shrunk outline
/// that splits opens every piece, one pad each; one that vanishes opens
/// nothing. A percentage moves the outline by its smaller per-edge growth
/// over the pad's size on `face`. Per-layer sizes do not change a custom
/// pad's outline, so they only decide whether the face opens.
pub fn pad_openings_on(board: &PcbBoard, pad: &Pad, kind: MaskKind, face: CopperLayer) -> Vec<Pad> {
    let Some(opening) = board.pad_opening_on(pad, kind, face) else {
        return Vec::new();
    };
    if pad.shape != PadShape::Custom {
        return vec![opening];
    }
    let by_mm = board.pad_mask_value(pad, kind).edge_mm(pad.size_on(face));
    let Some(pieces) = offset_outline(&pad.custom_outline, by_mm) else {
        return vec![opening];
    };
    pieces
        .into_iter()
        .map(|piece| Pad {
            custom_outline: piece,
            ..opening.clone()
        })
        .collect()
}

/// `outline` (pad-local mm) moved out by `by_mm` on every side, or in for a
/// negative value: each piece's outer ring, counter-clockwise. `None` keeps
/// the outline as it is: no movement at the nm, or an outline the geometry
/// refuses (the pad's shape then refuses it as for its copper).
///
/// A grown outline that closes round a gap (a C whose mouth fills) opens
/// over the gap too: a pad carries one ring, so the hole is not kept.
fn offset_outline(outline: &[Point], by_mm: f64) -> Option<Vec<Vec<Point>>> {
    let by = mm_to_nm(by_mm, "pad.mask_expansion").ok()?;
    if by == 0 || outline_fault(outline).is_some() {
        return None;
    }
    let ring = (outline.iter())
        .map(|&corner| PointNm::from_mm(corner, "pad.outline"))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let pieces = offset(&[Polygon::new(ring, Vec::new())], by);
    Some(
        pieces
            .into_iter()
            .filter(|piece| piece.outer.len() >= 3)
            .map(|piece| piece.outer.into_iter().map(PointNm::to_mm).collect())
            .collect(),
    )
}

#[cfg(test)]
#[path = "pad_opening_tests.rs"]
mod tests;
