//! A library pad's solder mask and paste margins as the board pad's own
//! expansions (#4263). Rules: `docs/architecture/library-footprint-bindings.md`,
//! "Board footprints".

use signex_types::format::mm_as_stored_nm;
use signex_types::part::FootprintResolveError;
use signex_types::pcb;
use signex_types::pcb_layer::{BoardSide, TechnicalLayer};
use signex_types::pcb_pad_mask::{MaskKind, MaskValue, PadMask};
use signex_types::pcb_pad_shape::{PadShapeFault, pad_shape_fault};

use super::unconvertible;
use crate::primitive::footprint::Pad;

/// The expansions `board`, the board form of `pad`, is placed with. A side's
/// own margin wins over the pad's global one, and only sides that open count:
/// the bottom margin of a top surface pad reaches no output. Two open sides
/// with different margins do not fit the board's one value, so they refuse,
/// as does a margin whose opening the fabrication output could not build.
pub(super) fn pad_mask(pad: &Pad, board: &pcb::Pad) -> Result<PadMask, FootprintResolveError> {
    use TechnicalLayer::{PasteBottom, PasteTop, SolderMaskBottom, SolderMaskTop};
    // A library footprint is placed top side up (`top_side_footprint`).
    let opens = board.opening_layers(BoardSide::Top);
    let mut mask = PadMask::RULE;
    for (kind, layers, global, sides, differ, unstorable, unbuildable) in [
        (
            MaskKind::Solder,
            [SolderMaskTop, SolderMaskBottom],
            pad.solder_mask_margin,
            [pad.mask_margin_top, pad.mask_margin_bottom],
            "pad solder mask margins that differ between top and bottom",
            "pad solder mask margin",
            "pad solder mask opening",
        ),
        (
            MaskKind::Paste,
            [PasteTop, PasteBottom],
            pad.paste_margin,
            [pad.paste_margin_top, pad.paste_margin_bottom],
            "pad paste margins that differ between top and bottom",
            "pad paste margin",
            "pad paste opening",
        ),
    ] {
        let mut open = sides
            .into_iter()
            .zip(layers)
            .filter_map(|(side, layer)| opens.contains(&layer).then_some(side.or(global)));
        let Some(margin) = open.next() else {
            continue;
        };
        let stored = |margin: Option<f64>| match margin {
            None => Ok(None),
            Some(mm) => mm_as_stored_nm(mm)
                .map(Some)
                .ok_or_else(|| unconvertible(unstorable, format!("pad {}: {mm}", pad.number))),
        };
        let nm = stored(margin)?;
        for other in open {
            if stored(other)? != nm {
                return Err(unconvertible(
                    differ,
                    format!("pad {}: {}, {}", pad.number, text(margin), text(other)),
                ));
            }
        }
        let value = margin.map(|mm| MaskValue::Length { mm });
        if let Some(fault) = value.and_then(|value| opening_fault(board, value)) {
            return Err(unconvertible(
                unbuildable,
                format!("pad {}: {fault}", pad.number),
            ));
        }
        mask.set(kind, value);
    }
    Ok(mask)
}

/// Why the opening `value` makes over `board`'s copper cannot be built
/// (#4328): a trapezoid shrunk past what its edge delta allows. A custom
/// pad's opening is its outline offset, not its box, so it is not judged.
fn opening_fault(board: &pcb::Pad, value: MaskValue) -> Option<PadShapeFault> {
    if board.shape == pcb::PadShape::Custom {
        return None;
    }
    let size = value.opens(board.size)?;
    pad_shape_fault(&pcb::Pad {
        size,
        ..board.clone()
    })
}

fn text(margin: Option<f64>) -> String {
    margin.map_or_else(|| "board rule".to_string(), |mm| format!("{mm} mm"))
}
