//! Footprint copper drawings that give no copper (#2912): the check cannot
//! see them, and the Gerber leaves them out, so the report names each one
//! by its footprint's designator and its place among the drawings.

use pcb_geom::{DrawnCopperFault, ItemRef, footprint_copper_faults};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::findings::item_id;

/// A footprint's drawing on copper left out of the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedDrawing {
    pub footprint: Uuid,
    /// The footprint's designator, as the board holds it.
    pub designator: String,
    /// The drawing's place in the footprint's `graphics`, from 0.
    pub index: u32,
    pub fault: DrawnCopperFault,
}

/// Every footprint drawing on copper of `board` that gives no copper, in
/// board order.
pub(crate) fn skipped_drawings(board: &PcbBoard) -> Vec<SkippedDrawing> {
    let mut out = Vec::new();
    for footprint in &board.footprints {
        for (index, fault) in footprint_copper_faults(footprint) {
            out.push(SkippedDrawing {
                footprint: footprint.uuid,
                designator: footprint.reference.clone(),
                index: u32::try_from(index).unwrap_or(u32::MAX),
                fault,
            });
        }
    }
    out
}

/// The warning that names `skipped`; shared with Run DRC's Messages.
pub fn skipped_drawing_warning(skipped: &SkippedDrawing) -> String {
    let id = item_id(&ItemRef::FootprintGraphic {
        footprint: skipped.footprint,
        index: skipped.index,
    });
    format!(
        "DRC: copper drawing {} of footprint {} ({id}) was left out of the check: {}",
        skipped.index,
        skipped.designator,
        fault_text(skipped.fault)
    )
}

fn fault_text(fault: DrawnCopperFault) -> String {
    match fault {
        DrawnCopperFault::UnknownKind => "its kind is not one this build draws".into(),
        DrawnCopperFault::MissingPoints => "it lacks the points its shape needs".into(),
        DrawnCopperFault::Geometry(error) => error.to_string(),
    }
}
