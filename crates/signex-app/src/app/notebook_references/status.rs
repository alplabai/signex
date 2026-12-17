//! The notebook segment of a sheet's status bar (#3470, mockup row 197):
//! how many notebook blocks name the one selected part ("R7 · 3 notebook
//! blocks"), and while the badges show, how many parts and nets of the
//! sheet carry one. Read from the badges of the last notebook read.

use signex_i18n::{I18n, Localized, ids, t};
use signex_notebook::{Badge, BadgeTarget, badge_of};
use signex_types::schematic::{SelectedKind, selected_objects};

use crate::app::Signex;
use crate::canvas::CanvasSlot;
use crate::schematic_runtime::notebook_badges::{badged_on_sheet, shown_designator};
use crate::status_bar::NotebookReadout;

impl Signex {
    /// The notebook segment of `window`'s bar; `None` off a sheet or with
    /// neither a selected part the notebook writes about nor badges shown.
    pub(crate) fn status_notebook(&self, window: iced::window::Id) -> Option<NotebookReadout> {
        let tab = self.status_sheet_tab(window)?;
        let canvas = self.interaction_state.canvas_for_window(window);
        let i18n = &self.ui_state.i18n;
        let selection = selected_part_blocks(canvas, &self.ui_state.annotations.badges, i18n);
        let badges = self
            .notebook_badge_view(Some(tab.path.as_path()))
            .badges
            .and_then(|marks| {
                let snapshot = canvas.active_snapshot()?;
                let (parts, nets) = badged_on_sheet(snapshot, marks, &canvas.designators);
                Some(t!(
                    i18n, ids::NOTEBOOK_STATUS_BADGES,
                    "parts" => parts, "nets" => nets
                ))
            });
        (selection.is_some() || badges.is_some()).then_some(NotebookReadout { selection, badges })
    }
}

/// "R7 · 3 notebook blocks" when the selection is one part the notebook
/// writes about.
fn selected_part_blocks(canvas: &CanvasSlot, badges: &[Badge], i18n: &I18n) -> Option<Localized> {
    let objects = selected_objects(&canvas.selected);
    let [only] = objects.as_slice() else {
        return None;
    };
    if only.kind != SelectedKind::Symbol {
        return None;
    }
    let snapshot = canvas.active_snapshot()?;
    let symbol = snapshot.symbols.iter().find(|s| s.uuid == only.uuid)?;
    let name = shown_designator(&canvas.designators, symbol);
    let count = badge_of(badges, &BadgeTarget::Part(name.to_string()))?.count();
    (count > 0).then(|| {
        t!(
            i18n, ids::NOTEBOOK_STATUS_SELECTION_BLOCKS,
            "name" => name, "count" => count
        )
    })
}
