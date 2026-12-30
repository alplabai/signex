//! Board pads whose shape cannot be built (#4288): a trapezoid or custom
//! pad whose parameters make no copper (`pcb_pad_shape::pad_shape_fault`).
//! The board reader refuses such a pad (#2242), so only a board made in
//! memory holds one. No output draws it and the checks cannot measure it,
//! so the fabrication outputs refuse the board and a run is not clean.

use signex_i18n_ids::{Translatable, ids};
use signex_types::pcb::{Footprint, Pad, PcbBoard};
use signex_types::pcb_pad_shape::{PadShapeFault, pad_shape_fault};
use uuid::Uuid;

/// A pad whose shape cannot be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnbuildablePad {
    pub pad: Uuid,
    /// Its footprint's designator, or the footprint's id when it has none;
    /// `None` for a free pad (#2373).
    pub designator: Option<String>,
    /// The pad's number as the board holds it; it may be empty.
    pub number: String,
    pub fault: PadShapeFault,
}

/// Each pad of `board` whose shape cannot be built: the footprints' pads in
/// board order, then the free pads.
pub fn unbuildable_pads(board: &PcbBoard) -> Vec<UnbuildablePad> {
    let footprint_pads = (board.footprints.iter()).flat_map(|footprint| {
        let designator = designator_of(footprint);
        (footprint.pads.iter()).map(move |pad| (Some(designator.clone()), pad))
    });
    let free_pads = board.free.pads.iter().map(|pad| (None, pad));
    (footprint_pads.chain(free_pads))
        .filter_map(|(designator, pad): (Option<String>, &Pad)| {
            Some(UnbuildablePad {
                pad: pad.uuid,
                designator,
                number: pad.number.clone(),
                fault: pad_shape_fault(pad)?,
            })
        })
        .collect()
}

/// How a footprint is named in a run's notes and the fabrication refusals:
/// its designator, or its id when it has none (#4288, #4328).
pub fn designator_of(footprint: &Footprint) -> String {
    match footprint.reference.trim() {
        "" => footprint.uuid.to_string(),
        named => named.to_string(),
    }
}

/// What is wrong with a pad's shape, in the catalog's words: the same
/// sentence the footprint editor's sketch warnings use.
pub fn pad_shape_fault_message(fault: PadShapeFault) -> Translatable {
    Translatable::new(match fault {
        PadShapeFault::DeltaNotStorable => ids::SKETCH_WARNING_FAULT_DELTA_NOT_STORABLE,
        PadShapeFault::DeltaMissing => ids::SKETCH_WARNING_FAULT_DELTA_MISSING,
        PadShapeFault::DeltaOnBothAxes => ids::SKETCH_WARNING_FAULT_DELTA_ON_BOTH_AXES,
        PadShapeFault::DeltaTooWide => ids::SKETCH_WARNING_FAULT_DELTA_TOO_WIDE,
        PadShapeFault::OutlineNotStorable => ids::SKETCH_WARNING_FAULT_OUTLINE_NOT_STORABLE,
        PadShapeFault::OutlineTooFewCorners => ids::SKETCH_WARNING_FAULT_OUTLINE_TOO_FEW_CORNERS,
        PadShapeFault::OutlineCrossesItself => ids::SKETCH_WARNING_FAULT_OUTLINE_CROSSES_ITSELF,
        PadShapeFault::OutlineHasNoArea => ids::SKETCH_WARNING_FAULT_OUTLINE_HAS_NO_AREA,
    })
}

/// The pad as a list item: "pad 3 of U1: <fault>", or "free pad <id>:
/// <fault>"; `rest` the items after it. Shared by the fab refusal and the
/// run notes.
pub fn unbuildable_pad_item(pad: &UnbuildablePad, rest: Option<Translatable>) -> Translatable {
    let id = match (&pad.designator, rest.is_some()) {
        (Some(_), false) => ids::DRC_NOTE_PAD_UNBUILDABLE_ITEM,
        (Some(_), true) => ids::DRC_NOTE_PAD_UNBUILDABLE_ITEM_THEN,
        (None, false) => ids::DRC_NOTE_FREE_PAD_UNBUILDABLE_ITEM,
        (None, true) => ids::DRC_NOTE_FREE_PAD_UNBUILDABLE_ITEM_THEN,
    };
    let item = Translatable::new(id)
        .arg("pad", pad.pad.to_string())
        .arg("number", pad.number.as_str())
        .arg("designator", pad.designator.as_deref().unwrap_or(""))
        .arg("fault", pad_shape_fault_message(pad.fault));
    match rest {
        None => item,
        Some(rest) => item.arg("rest", rest),
    }
}

/// `pads` as one message, each pad nesting the ones after it, as
/// `failed_fills_list` nests the pours; `None` for no pad.
pub fn unbuildable_pads_list(pads: &[UnbuildablePad]) -> Option<Translatable> {
    (pads.iter().rev()).fold(None, |rest, pad| Some(unbuildable_pad_item(pad, rest)))
}
