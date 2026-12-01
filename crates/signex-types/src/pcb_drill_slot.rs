//! An exact slotted drill (#3128): a pad hole as wide as its drill and
//! `length` long end to end, along an axis turned `rotation` degrees from
//! the pad's own x axis (counter-clockwise, the sense a pad turns). A pad
//! carries it in `DrillDef::slot`; the drill files, DRC and the board views
//! read its ends from `pcb_geom::pad_drill_slot`, so every output cuts the
//! same slot.
//!
//! A drill with `shape == "oval"` and no `slot` is the older board slot,
//! whose length follows the pad; it reads as before.

use serde::{Deserialize, Serialize};

use crate::format::mm_as_stored_nm;

/// The exact length and axis of a slotted drill.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DrillSlot {
    /// End to end, mm; at least the drill's width.
    pub length: f64,
    /// The axis's turn from the pad's own x axis, degrees counter-clockwise.
    pub rotation: f64,
}

/// Why a slot cannot be cut or stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrillSlotFault {
    /// A length or turn that is not a finite number a file can store.
    NotStorable,
    /// A slot shorter than the drill is wide.
    ShorterThanDrill,
}

impl DrillSlotFault {
    /// What the fault names, for a refusal message.
    pub fn field(self) -> &'static str {
        match self {
            DrillSlotFault::NotStorable => "slotted drill value that is not a number",
            DrillSlotFault::ShorterThanDrill => "slotted drill shorter than its width",
        }
    }
}

impl DrillSlot {
    /// What keeps this slot of a `width` mm drill off the board, if anything.
    /// Judged on the whole nm a file stores, so a slot that passes re-opens.
    pub fn fault(&self, width: f64) -> Option<DrillSlotFault> {
        let length = mm_as_stored_nm(self.length);
        let width = mm_as_stored_nm(width);
        match (length, width) {
            (Some(length), Some(width)) if self.rotation.is_finite() => {
                (length < width).then_some(DrillSlotFault::ShorterThanDrill)
            }
            _ => Some(DrillSlotFault::NotStorable),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_shorter_than_its_drill_or_not_a_number_is_a_fault() {
        let slot = |length, rotation| DrillSlot { length, rotation };
        assert_eq!(slot(2.0, 0.0).fault(0.8), None);
        assert_eq!(slot(0.8, 0.0).fault(0.8), None);
        assert_eq!(
            slot(0.7, 0.0).fault(0.8),
            Some(DrillSlotFault::ShorterThanDrill)
        );
        assert_eq!(
            slot(f64::NAN, 0.0).fault(0.8),
            Some(DrillSlotFault::NotStorable)
        );
        assert_eq!(
            slot(2.0, f64::INFINITY).fault(0.8),
            Some(DrillSlotFault::NotStorable)
        );
    }
}
