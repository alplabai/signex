//! The units each editor family offers and remembers (#3476). The schematic
//! family (sheets, the symbol editor) offers mm / mils / inch, the board
//! family (boards, the footprint editor) mm / mils / µm. Each keeps its own
//! unit in `prefs.json` (`unit`, `board_unit`); the active tab shows its
//! family's, so a tab switch never loses a pick.

use iced::Task;
use signex_types::coord::Unit;

use super::*;
use crate::app::Message;

const SCHEMATIC_UNITS: &[Unit] = &Unit::SCHEMATIC;
const BOARD_UNITS: &[Unit] = &Unit::BOARD;

/// An editor family sharing one remembered unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnitFamily {
    Schematic,
    Board,
}

impl UnitFamily {
    /// The units the family's Units control offers.
    pub(crate) fn set(self) -> &'static [Unit] {
        match self {
            Self::Schematic => SCHEMATIC_UNITS,
            Self::Board => BOARD_UNITS,
        }
    }
}

impl Signex {
    /// The family of the active document; `None` for a tab with no Units
    /// control, which leaves the unit as it is.
    pub(crate) fn active_unit_family(&self) -> Option<UnitFamily> {
        if self.has_active_pcb() {
            return Some(UnitFamily::Board);
        }
        let docs = &self.document_state;
        let tab = docs.tabs.get(docs.active_tab)?;
        if tab.kind.as_footprint_editor().is_some() {
            return Some(UnitFamily::Board);
        }
        self.has_active_schematic().then_some(UnitFamily::Schematic)
    }

    /// The units the Units control of the active document offers.
    pub(crate) fn active_unit_set(&self) -> Option<&'static [Unit]> {
        self.active_unit_family().map(UnitFamily::set)
    }

    /// Show the active family's remembered unit; one its set lacks (µm on a
    /// schematic, inch on a board) reads as mm.
    pub(crate) fn settle_unit_for_active_document(&mut self) {
        let Some(family) = self.active_unit_family() else {
            return;
        };
        let remembered = match family {
            UnitFamily::Schematic => self.ui_state.schematic_unit,
            UnitFamily::Board => self.ui_state.board_unit,
        };
        self.ui_state.unit = remembered.settled_in(family.set());
    }

    /// Pick `unit` for the active family (the schematic's when no document
    /// is active), remember it and write it to `prefs.json` off the UI
    /// thread. The other family's unit is untouched.
    pub(crate) fn set_unit(&mut self, unit: Unit) -> Task<Message> {
        self.ui_state.unit = unit;
        match self.active_unit_family() {
            Some(UnitFamily::Board) => {
                self.ui_state.board_unit = unit;
                crate::fonts::background_pref_write("board_unit", move || {
                    crate::fonts::write_board_unit_pref(unit)
                })
            }
            _ => {
                self.ui_state.schematic_unit = unit;
                crate::fonts::background_pref_write("unit", move || {
                    crate::fonts::write_unit_pref(unit)
                })
            }
        }
    }
}
