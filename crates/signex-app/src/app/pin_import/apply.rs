//! The preview's plan, worked out from the live sheets, and Apply: the
//! ticked rows become net labels at the pin tips, written as one undo step.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::{Command, pin_label};
use signex_output::pin_assign::{self, PinPlan, PinPlanError, PinPlanRow};
use signex_types::object_id::IdSource;
use signex_types::schematic::{LabelType, SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use super::PinRowKey;
use crate::app::engine_ids::app_ids;
use crate::app::state::ModalId;
use crate::app::{Message, Signex, UndoGroupKind};

/// What the typed reference gives.
#[derive(Debug, Clone)]
pub(crate) enum PartPlan {
    /// Nothing typed yet.
    Blank,
    /// No placed symbol of the project's open sheets has that reference.
    Missing,
    Planned(PinPlan),
}

/// The plan for the open preview against the sheets as they are now.
#[derive(Debug, Clone)]
pub(crate) struct PinImportPlan {
    /// The path of each sheet a row's `sheet` index names, in plan order.
    pub paths: Vec<PathBuf>,
    pub part: PartPlan,
}

/// One `PlaceLabel` per row, grouped by the sheet it goes on. Each label is a
/// local net label named for the row's net, on the pin's tip and reading
/// outward, under an id from `ids`. A row that replaces labels on its tip
/// deletes them first, in the same batch.
fn label_commands(
    rows: &[&PinPlanRow],
    paths: &[PathBuf],
    ids: &mut dyn IdSource,
) -> BTreeMap<PathBuf, Vec<Command>> {
    let mut by_sheet: BTreeMap<PathBuf, Vec<Command>> = BTreeMap::new();
    let mut deleted: HashSet<Uuid> = HashSet::new();
    for row in rows {
        let doomed: Vec<SelectedItem> = (row.replaces.iter())
            .filter(|id| deleted.insert(**id))
            .map(|id| SelectedItem::new(*id, SelectedKind::Label))
            .collect();
        if !doomed.is_empty() {
            by_sheet
                .entry(paths[row.sheet].clone())
                .or_default()
                .push(Command::DeleteSelection { items: doomed });
        }
        let label = pin_label(
            ids.next_id(),
            LabelType::Net,
            row.net.as_str(),
            row.tip,
            row.outward,
        );
        by_sheet
            .entry(paths[row.sheet].clone())
            .or_default()
            .push(Command::PlaceLabel { label });
    }
    by_sheet
}

impl Signex {
    /// What Apply would do now: the open preview's file against the open
    /// sheets of its project. `None` with no preview, or when the sheet
    /// Import was started on is closed.
    pub(crate) fn pin_import_plan(&self) -> Option<PinImportPlan> {
        let state = self.ui_state.pin_import.as_deref()?;
        self.document_state.engines.get(&state.sheet)?;
        let wanted = self.open_project_sheets(&state.sheet);
        let documents = self.parameter_documents_of(&wanted);
        let paths: Vec<PathBuf> = (documents.iter())
            .map(|sheet| sheet.path.to_path_buf())
            .collect();
        let part_ref = state.part_ref.trim();
        if part_ref.is_empty() {
            return Some(PinImportPlan {
                paths,
                part: PartPlan::Blank,
            });
        }
        let sheets: Vec<(&Path, &SchematicSheet)> = (documents.iter())
            .map(|sheet| (sheet.path, sheet.doc))
            .collect();
        let part = match pin_assign::plan(&sheets, part_ref, &state.parsed) {
            Ok(plan) => PartPlan::Planned(plan),
            Err(PinPlanError::PartNotFound { .. }) => PartPlan::Missing,
        };
        Some(PinImportPlan { paths, part })
    }

    /// How many of the project's pages no open sheet holds: they are not
    /// searched, and the preview says so.
    pub(crate) fn pin_import_closed_sheets(&self) -> usize {
        self.closed_project_pages().len()
    }

    /// The reference field changed: the plan is worked out again, and the
    /// ticks go back to their defaults.
    pub(super) fn change_pin_import_part(&mut self, text: String) {
        if let Some(state) = self.ui_state.pin_import.as_mut() {
            state.part_ref = text;
            state.flipped.clear();
        }
    }

    /// A row's tick was pressed.
    pub(super) fn toggle_pin_import_row(&mut self, key: PinRowKey) {
        let Some(state) = self.ui_state.pin_import.as_mut() else {
            return;
        };
        if !state.flipped.remove(&key) {
            state.flipped.insert(key);
        }
    }

    /// Apply: a net label on every ticked row's tip, as one undo step across
    /// the sheets (the Parameter Manager's own edit path, so a sheet that is
    /// not open, held or read-only refuses the whole import). The preview
    /// stays open when nothing is ticked or the edit was refused.
    pub(super) fn accept_pin_import(&mut self) -> Task<Message> {
        let Some(plan) = self.pin_import_plan() else {
            return Task::none();
        };
        let PartPlan::Planned(planned) = &plan.part else {
            return Task::none();
        };
        let Some(state) = self.ui_state.pin_import.as_deref() else {
            return Task::none();
        };
        let rows = state.ticked_rows(planned);
        if rows.is_empty() {
            return Task::none();
        }
        let by_sheet = label_commands(&rows, &plan.paths, &mut app_ids());
        // An open typing run would fold the import into the last cell's step.
        self.end_parameter_edit_runs();
        if !self.apply_sheet_commands(by_sheet, "Pin import", UndoGroupKind::PinImport) {
            return Task::none();
        }
        self.close_pin_import()
    }

    /// Close the preview; nothing more is applied.
    pub(crate) fn close_pin_import(&mut self) -> Task<Message> {
        self.ui_state.pin_import = None;
        self.close_detached_modal(ModalId::PinImport)
    }
}
