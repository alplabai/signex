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
        active_unit_family(self)
    }

    /// The units the Units control of the active document offers.
    pub(crate) fn active_unit_set(&self) -> Option<&'static [Unit]> {
        active_unit_set(self)
    }

    /// Show the active family's remembered unit; one its set lacks (µm on a
    /// schematic, inch on a board) reads as mm.
    pub(crate) fn settle_unit_for_active_document(&mut self) {
        settle_unit_for_active_document(self)
    }

    /// Pick `unit` for the active family (the schematic's when no document
    /// is active), remember it and write it to `prefs.json` off the UI
    /// thread. The other family's unit is untouched.
    pub(crate) fn set_unit(&mut self, unit: Unit) -> Task<Message> {
        set_unit(self, unit)
    }
}

fn active_unit_family(app: &Signex) -> Option<UnitFamily> {
    if app.has_active_pcb() {
        return Some(UnitFamily::Board);
    }
    let docs = &app.document_state;
    let tab = docs.tabs.get(docs.active_tab)?;
    if tab.kind.as_footprint_editor().is_some() {
        return Some(UnitFamily::Board);
    }
    app.has_active_schematic().then_some(UnitFamily::Schematic)
}

fn active_unit_set(app: &Signex) -> Option<&'static [Unit]> {
    app.active_unit_family().map(UnitFamily::set)
}

fn settle_unit_for_active_document(app: &mut Signex) {
    let Some(family) = app.active_unit_family() else {
        return;
    };
    let remembered = match family {
        UnitFamily::Schematic => app.ui_state.schematic_unit,
        UnitFamily::Board => app.ui_state.board_unit,
    };
    app.ui_state.unit = remembered.settled_in(family.set());
}

fn set_unit(app: &mut Signex, unit: Unit) -> Task<Message> {
    app.ui_state.unit = unit;
    match app.active_unit_family() {
        Some(UnitFamily::Board) => {
            app.ui_state.board_unit = unit;
            crate::fonts::background_pref_write("board_unit", move || {
                crate::fonts::write_board_unit_pref(unit)
            })
        }
        _ => {
            app.ui_state.schematic_unit = unit;
            crate::fonts::background_pref_write("unit", move || crate::fonts::write_unit_pref(unit))
        }
    }
}
