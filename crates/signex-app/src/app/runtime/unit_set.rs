//! The units the active editor offers (#3476): a schematic mm / mils /
//! inch, a board and the footprint editor mm / mils / µm. The unit stays one
//! app-wide choice; a document whose set lacks it reads in mm.

use signex_types::coord::Unit;

use super::*;

const SCHEMATIC_UNITS: &[Unit] = &Unit::SCHEMATIC;
const BOARD_UNITS: &[Unit] = &Unit::BOARD;

impl Signex {
    /// The units the Units control of the active document offers; `None`
    /// for a tab with no such control, which leaves the unit as it is.
    pub(crate) fn active_unit_set(&self) -> Option<&'static [Unit]> {
        if self.has_active_pcb() {
            return Some(BOARD_UNITS);
        }
        let docs = &self.document_state;
        let tab = docs.tabs.get(docs.active_tab)?;
        if tab.kind.as_footprint_editor().is_some() {
            return Some(BOARD_UNITS);
        }
        self.has_active_schematic().then_some(SCHEMATIC_UNITS)
    }

    /// Put the app unit in the active document's set: a unit it lacks
    /// (µm on a schematic, inch on a board) reads as mm.
    pub(crate) fn settle_unit_for_active_document(&mut self) {
        if let Some(set) = self.active_unit_set() {
            self.ui_state.unit = self.ui_state.unit.settled_in(set);
        }
    }
}
