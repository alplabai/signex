//! The notebook segment of a sheet's status bar (#3470, mockup row 197):
//! how many notebook blocks name the one selected part ("Selected R7 · 3
//! notebook blocks"), and while the badges show, how many parts and nets
//! of the sheet carry one. Read from the badges of the last notebook read,
//! and only for a sheet of the project that read was for.

use std::path::Path;

use signex_i18n::{I18n, Localized, ids, t};
use signex_notebook::{Badge, BadgeTarget, badge_of};
use signex_types::schematic::{SelectedKind, selected_objects};

use crate::app::Signex;
use crate::canvas::CanvasSlot;
use crate::schematic_runtime::notebook_badges::{
    NotebookBadges, badged_on_sheet, shown_designator,
};
use crate::status_bar::NotebookReadout;

impl Signex {
    /// The notebook segment of `window`'s bar; `None` off a sheet, on a
    /// sheet of another project than the notebook read, or with neither a
    /// selected part the notebook writes about nor a badge on the sheet.
    pub(crate) fn status_notebook(&self, window: iced::window::Id) -> Option<NotebookReadout> {
        let tab = self.status_sheet_tab(window)?;
        if !self.of_scanned_project(&tab.path) {
            return None;
        }
        let canvas = self.interaction_state.canvas_for_window(window);
        let state = &self.ui_state.annotations;
        let i18n = &self.ui_state.i18n;
        let selection = selected_part_blocks(canvas, &state.badges, i18n);
        let badges = if state.badges_hidden {
            None
        } else {
            sheet_summary(canvas, &state.badge_marks, i18n)
        };
        (selection.is_some() || badges.is_some()).then_some(NotebookReadout { selection, badges })
    }

    /// Whether the sheet at `path` is of the project the last notebook
    /// read was for, the test the badges on the canvas make.
    fn of_scanned_project(&self, path: &Path) -> bool {
        let scanned = self.ui_state.annotations.target.as_ref().map(|t| t.0);
        let project = self.document_state.document_project(path).map(|p| p.id);
        project.is_some() && project == scanned
    }
}

/// "Notebook badges on · 12 parts and 3 nets carry notes on this sheet";
/// `None` when no part or net of the sheet carries a badge (a project with
/// no notebook among them).
fn sheet_summary(canvas: &CanvasSlot, marks: &NotebookBadges, i18n: &I18n) -> Option<Localized> {
    if marks.is_empty() {
        return None;
    }
    let snapshot = canvas.active_snapshot()?;
    let (parts, nets) = badged_on_sheet(snapshot, marks, &canvas.designators);
    (parts > 0 || nets > 0).then(|| {
        t!(
            i18n, ids::NOTEBOOK_STATUS_BADGES,
            "parts" => parts, "nets" => nets
        )
    })
}

/// "Selected R7 · 3 notebook blocks" when the selection is one part the
/// notebook writes about.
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
