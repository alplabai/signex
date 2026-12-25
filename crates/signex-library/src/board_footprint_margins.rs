//! A library pad's solder mask and paste margins as the board pad's own
//! expansions (#4263). Rules: `docs/architecture/library-footprint-bindings.md`,
//! "Board footprints".

use signex_types::format::{mm_as_stored_nm, parse_pcb_layer};
use signex_types::part::FootprintResolveError;
use signex_types::pcb::{self, PadType};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
use signex_types::pcb_pad_mask::{MaskKind, MaskValue, PadMask};

use super::unconvertible;
use crate::primitive::footprint::Pad;

/// The expansions `board`, the board form of `pad`, is placed with. A side's
/// own margin wins over the pad's global one, and only sides that open count:
/// the bottom margin of a top surface pad reaches no output. Two open sides
/// with different margins do not fit the board's one value, so they refuse.
pub(super) fn pad_mask(pad: &Pad, board: &pcb::Pad) -> Result<PadMask, FootprintResolveError> {
    let mut mask = PadMask::RULE;
    for (kind, global, sides, differ, unstorable) in [
        (
            MaskKind::Solder,
            pad.solder_mask_margin,
            [pad.mask_margin_top, pad.mask_margin_bottom],
            "pad solder mask margins that differ between top and bottom",
            "pad solder mask margin",
        ),
        (
            MaskKind::Paste,
            pad.paste_margin,
            [pad.paste_margin_top, pad.paste_margin_bottom],
            "pad paste margins that differ between top and bottom",
            "pad paste margin",
        ),
    ] {
        let mut open = sides
            .into_iter()
            .zip(open_sides(board, kind))
            .filter_map(|(side, opens)| opens.then_some(side.or(global)));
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
        mask.set(kind, margin.map(|mm| MaskValue::Length { mm }));
    }
    Ok(mask)
}

fn text(margin: Option<f64>) -> String {
    margin.map_or_else(|| "board rule".to_string(), |mm| format!("{mm} mm"))
}

/// Whether `pad`, placed on the top side, has a `kind` opening on the top and
/// on the bottom, as the fabrication output reads it: the mask and paste
/// layers it lists, or its type's openings when it lists none.
fn open_sides(pad: &pcb::Pad, kind: MaskKind) -> [bool; 2] {
    use TechnicalLayer::{PasteBottom, PasteTop, SolderMaskBottom, SolderMaskTop};
    let lists = |layer| {
        pad.layers
            .iter()
            .any(|token| parse_pcb_layer(token) == Some(PcbLayer::Technical(layer)))
    };
    let solder = [lists(SolderMaskTop), lists(SolderMaskBottom)];
    let paste = [lists(PasteTop), lists(PasteBottom)];
    if solder.into_iter().chain(paste).any(|listed| listed) {
        return match kind {
            MaskKind::Solder => solder,
            MaskKind::Paste => paste,
        };
    }
    match (pad.pad_type, kind) {
        (PadType::Smd, _) | (PadType::Connect, MaskKind::Solder) => [true, false],
        (PadType::Thru | PadType::NpThru, MaskKind::Solder) => [true, true],
        (_, MaskKind::Paste) => [false, false],
    }
}
