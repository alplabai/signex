//! Pads whose mask or paste opening cannot be built (#4328, #4335): a
//! trapezoid whose expansion shrinks it past what its edge delta allows,
//! from values a board file can hold. The fabrication outputs refuse the
//! board and name each opening (`FabError::OpeningsUnbuildable`); a run
//! names them too and is not clean, as for a pad whose copper cannot be
//! built (#4288). The pad's copper is still checked and drawn.

use pcb_geom::{Side, pad_openings_on};
use signex_i18n_ids::{Translatable, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, Pad, PadType, PcbBoard};
use signex_types::pcb_layer::{BoardSide, CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_pad_mask::MaskKind;
use signex_types::pcb_pad_shape::{PadShapeFault, pad_shape_fault};
use uuid::Uuid;

use crate::pad_shape_fault_message;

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

/// The mask openings and paste of a pad: the mask and paste layers it
/// lists, or, when it lists none, its type's default (a surface pad opens
/// the mask and takes paste on its footprint's side, a connector pad only
/// opens the mask, a hole opens the mask on both faces). The one rule the
/// fabrication images and the run read.
pub fn pad_opening_faces(footprint: &Footprint, pad: &Pad) -> Vec<(MaskKind, BoardSide)> {
    use TechnicalLayer as T;
    let listed: Vec<(MaskKind, BoardSide)> = (pad.layers.iter())
        .filter_map(|t| match parse_pcb_layer(t)? {
            PcbLayer::Technical(T::SolderMaskTop) => Some((MaskKind::Solder, BoardSide::Top)),
            PcbLayer::Technical(T::SolderMaskBottom) => Some((MaskKind::Solder, BoardSide::Bottom)),
            PcbLayer::Technical(T::PasteTop) => Some((MaskKind::Paste, BoardSide::Top)),
            PcbLayer::Technical(T::PasteBottom) => Some((MaskKind::Paste, BoardSide::Bottom)),
            _ => None,
        })
        .collect();
    if !listed.is_empty() {
        return listed;
    }
    let side = match Side::of_layer(&footprint.layer) {
        Side::Top => BoardSide::Top,
        Side::Bottom => BoardSide::Bottom,
    };
    match pad.pad_type {
        PadType::Smd => vec![(MaskKind::Solder, side), (MaskKind::Paste, side)],
        PadType::Connect => vec![(MaskKind::Solder, side)],
        PadType::Thru | PadType::NpThru => vec![
            (MaskKind::Solder, BoardSide::Top),
            (MaskKind::Solder, BoardSide::Bottom),
        ],
    }
}

/// The outer copper layer under an opening on `side`: the one whose pad
/// size the opening follows.
pub fn opening_copper(side: BoardSide) -> CopperLayer {
    match side {
        BoardSide::Top => CopperLayer::Top,
        BoardSide::Bottom => CopperLayer::Bottom,
    }
}

/// Each opening of `board` that the images flash ([`pad_opening_faces`],
/// [`pad_openings_on`]) and that cannot be built, on a pad whose copper
/// can: the footprints' pads in board order, then the free pads. An
/// opening is judged at its size on its own face, as the image flashes it;
/// the inner sizes no opening flashes on are not read.
pub fn unbuildable_openings(board: &PcbBoard) -> Vec<UnbuildableOpening> {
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
                // Its copper refuses already (`unbuildable_pads`).
                continue;
            }
            for (kind, side) in pad_opening_faces(footprint, pad) {
                let copper = opening_copper(side);
                for opening in pad_openings_on(board, pad, kind, copper) {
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
    }
    out
}

/// The opening as a list item: "the paste opening of pad 3 of R1 on the
/// top (<fault>)", or of "free pad <id>"; `rest` the items after it.
/// Shared by the fabrication refusal, the comparison and the run notes.
pub fn unbuildable_opening_item(
    opening: &UnbuildableOpening,
    rest: Option<Translatable>,
) -> Translatable {
    let id = match (&opening.designator, rest.is_some()) {
        (Some(_), false) => ids::FAB_OUTPUTS_OPENING_UNBUILDABLE_ITEM,
        (Some(_), true) => ids::FAB_OUTPUTS_OPENING_UNBUILDABLE_ITEM_THEN,
        (None, false) => ids::FAB_OUTPUTS_FREE_PAD_OPENING_UNBUILDABLE_ITEM,
        (None, true) => ids::FAB_OUTPUTS_FREE_PAD_OPENING_UNBUILDABLE_ITEM_THEN,
    };
    let kind = match opening.kind {
        MaskKind::Paste => "paste",
        MaskKind::Solder => "solder",
    };
    let side = match opening.side {
        BoardSide::Top => "top",
        BoardSide::Bottom => "bottom",
    };
    let item = Translatable::new(id)
        .arg("kind", kind)
        .arg("side", side)
        .arg("pad", opening.pad.to_string())
        .arg("number", opening.number.as_str())
        .arg("designator", opening.designator.as_deref().unwrap_or(""))
        .arg("fault", pad_shape_fault_message(opening.fault));
    match rest {
        None => item,
        Some(rest) => item.arg("rest", rest),
    }
}

/// `openings` as one message, each nesting the ones after it; `None` for
/// no opening.
pub fn unbuildable_openings_list(openings: &[UnbuildableOpening]) -> Option<Translatable> {
    (openings.iter().rev()).fold(None, |rest, o| Some(unbuildable_opening_item(o, rest)))
}
