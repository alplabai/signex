//! Align on a board (#2373): the Align rows and the PCB Active Bar's Align
//! dropdown run the same commands as on a sheet, and on a board they line
//! the selected footprints up by their origins as one undo step, planned in
//! `state/commands/align.rs`. A selected pad stands for its footprint; a
//! locked footprint refuses the whole run, saying why.

use iced::Task;
use signex_engine::pcb::align::AlignTo;

use super::pcb_placement::run_on_selected_footprints;
use crate::active_bar::ActiveBarAction;
use crate::app::{Message, Signex};

/// The alignment an Align action asks for, on a board and on a sheet.
pub(super) fn align_to(action: &ActiveBarAction) -> Option<AlignTo> {
    Some(match action {
        ActiveBarAction::AlignLeft => AlignTo::Left,
        ActiveBarAction::AlignRight => AlignTo::Right,
        ActiveBarAction::AlignTop => AlignTo::Top,
        ActiveBarAction::AlignBottom => AlignTo::Bottom,
        ActiveBarAction::AlignHorizontalCenters => AlignTo::HorizontalCenters,
        ActiveBarAction::AlignVerticalCenters => AlignTo::VerticalCenters,
        ActiveBarAction::DistributeHorizontally => AlignTo::DistributeHorizontally,
        ActiveBarAction::DistributeVertically => AlignTo::DistributeVertically,
        ActiveBarAction::AlignToGrid => AlignTo::Grid,
        _ => return None,
    })
}

impl Signex {
    /// Run the Align command `command` on the board selection. `None` when
    /// the active tab is no PCB (the sheet path takes it then).
    pub(crate) fn align_pcb_selection(&mut self, command: &str) -> Option<Task<Message>> {
        self.has_active_pcb()
            .then(|| run_on_selected_footprints(self, command, "Align", Vec::new()))
    }
}

#[cfg(test)]
#[path = "pcb_align_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "pcb_align_turn_tests.rs"]
mod turn_tests;
