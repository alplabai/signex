//! Show on board (mockup row 193d): the PCB tab of the compared board comes
//! forward, or opens, with the difference's net and part selected. It goes
//! through the app's Cross Probe, which selects and frames the net and the
//! footprint of a part by name, so a difference with neither (a missing
//! outline, a file with no net) only brings the board forward.

use iced::Task;
use signex_gerber::Difference;
use signex_net::cross_probe::PartOccurrence;
use signex_types::pcb::PcbBoard;

use crate::app::state::cross_select::{CrossSelection, PendingProbe};
use crate::app::{Message, Signex};

/// What `difference` stands for on `board`: its net by name, and the part
/// of the pin it sits on, by the footprint's link to the schematic.
pub(super) fn cross_selection(board: &PcbBoard, difference: &Difference) -> CrossSelection {
    let mut parts = Vec::new();
    if let Some((reference, _pin)) = &difference.pin {
        let footprint = board.footprints.iter().find(|f| f.reference == *reference);
        if let Some(link) = footprint.and_then(|f| f.schematic_link.as_ref()) {
            parts.extend(link.units.iter().map(|unit| PartOccurrence {
                sheet: link.sheet.clone(),
                symbol: *unit,
            }));
        }
    }
    CrossSelection {
        parts,
        nets: difference.net.iter().cloned().collect(),
    }
}

impl Signex {
    /// Show the selected difference on the compared board's PCB tab.
    pub(super) fn show_compare_on_board(&mut self) -> Task<Message> {
        let Some(compare) = self
            .document_view
            .gerber_viewer
            .open
            .as_ref()
            .and_then(|open| open.compare.as_ref())
        else {
            return Task::none();
        };
        let Some(board) = compare.board.clone() else {
            return Task::none();
        };
        let what = compare
            .selected_difference()
            .map(|difference| cross_selection(&board.board, difference))
            .unwrap_or_default();
        let path = board.path.clone();
        let is_open = self.document_state.tabs.iter().any(|tab| tab.path == path);
        let mut opening = None;
        let mut task = Task::none();
        if is_open {
            self.activate_tab_for_path(&path);
        } else {
            match self.open_path_reported(path.clone()) {
                Ok(open) => task = open,
                // The open said why in Messages and the error notice.
                Err(_) => return Task::none(),
            }
            opening = Some(path.clone());
        }
        if !what.is_empty() {
            self.interaction_state.cross_select.pending = Some(PendingProbe {
                what,
                to_board: true,
                from: path,
                opening,
            });
        }
        task
    }
}
