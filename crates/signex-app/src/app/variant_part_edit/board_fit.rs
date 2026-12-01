//! `toggle_part_fit` on a board (#3371): the parts of the selected
//! footprints toggle in the active variant by the sheet's rule (`fit`). A
//! footprint names its part by its link to the sheet, else by its
//! designator, and its fit now is the one the board draws
//! (`runtime::board_not_fitted`). A footprint of a repeated sheet's copy is
//! linked to that copy, so it toggles that channel's part only.

use std::collections::BTreeSet;
use std::path::PathBuf;

use signex_types::project::PartRef;
use uuid::Uuid;

use crate::app::Signex;

/// The board a window shows and the footprints selected on it.
pub(super) struct BoardSelection {
    pub(super) path: PathBuf,
    pub(super) footprints: BTreeSet<Uuid>,
}

impl Signex {
    /// The board `window` shows with its selection: an undocked window's own
    /// board, else (`None` or the main window) the board in view, which is
    /// the window's own inside an undocked window's swap. `None` when the
    /// window shows no board.
    pub(super) fn board_selection_in(
        &self,
        window: Option<iced::window::Id>,
    ) -> Option<BoardSelection> {
        let undocked = window.filter(|id| self.ui_state.main_window_id != Some(*id));
        if let Some(id) = undocked {
            let path = self.undocked_pcb_path(id)?;
            let footprints = self
                .interaction_state
                .pcb_selections
                .get(&id)
                .map(|state| state.selection().footprints())
                .unwrap_or_default();
            return Some(BoardSelection { path, footprints });
        }
        self.active_pcb()?;
        let path = self.active_tab_path()?;
        let footprints = self
            .interaction_state
            .pcb_selection
            .selection()
            .footprints();
        Some(BoardSelection { path, footprints })
    }

    /// The part of each selected footprint, once, with whether the active
    /// variant fits it now. A footprint without a designator is left out: a
    /// variant entry is kept under its part's designator.
    pub(super) fn board_part_fits(&self, selection: &BoardSelection) -> Vec<(PartRef, bool)> {
        let Some(board) = self.document_state.pcb_board(&selection.path) else {
            return Vec::new();
        };
        let mut fits: Vec<(PartRef, bool)> = Vec::new();
        for (footprint, is_fitted) in
            self.footprint_fits(&selection.path, board, &selection.footprints)
        {
            let part = PartRef::new(footprint.reference.trim(), footprint.schematic_link.clone());
            if part.designator.is_empty() {
                continue;
            }
            if !fits.iter().any(|(known, _)| *known == part) {
                fits.push((part, is_fitted));
            }
        }
        fits
    }
}
