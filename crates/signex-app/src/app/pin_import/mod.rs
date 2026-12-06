//! Import Pin Assignments… (#1303): a pin file (`.ioc`, `.xdc` or a pin,net
//! table) read into a preview of what it does to one part of the project,
//! and Apply placing the ticked rows as net labels at the pin tips, as one
//! undo step across the project's sheets. The formats and the plan are
//! `signex_output::pin_assign`; the file dialog and the read run in a
//! `Task`. Decisions: docs/DECISIONS.md, "Import Pin Assignments".
//!
//! Nothing opens this flow from a menu or a command yet; the command, its
//! bridge and the menu row come next (#1303). Until then a
//! `PinImportMsg::ImportRequested` starts it.

mod apply;
mod read;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;

use iced::Task;
use signex_i18n::{Arg, ids};
use signex_output::pin_assign::{PinFile, PinPlan, PinPlanRow, PinRowState};
use uuid::Uuid;

pub(crate) use apply::{PartPlan, PinImportPlan};
pub(crate) use read::PinReadError;

use crate::app::{Message, ParameterManagerMsg, Signex};

impl From<PinImportMsg> for Message {
    fn from(msg: PinImportMsg) -> Self {
        Self::ParameterManager(ParameterManagerMsg::PinImport(msg))
    }
}

/// What a pin file read gives: the file, and its assignments or why not.
pub type PinFileRead = (PathBuf, Result<PinFile, PinReadError>);

/// What a row is, across a recomputed plan: the placed unit, its pin and the
/// net. The tick of a row is kept under this, so it survives the plan being
/// worked out again from the live sheets.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PinRowKey {
    symbol: Uuid,
    pin_number: String,
    pin_name: String,
    net: String,
}

impl PinRowKey {
    pub(crate) fn of(row: &PinPlanRow) -> Self {
        Self {
            symbol: row.symbol_uuid,
            pin_number: row.pin_number.clone(),
            pin_name: row.pin_name.clone(),
            net: row.net.clone(),
        }
    }
}

/// What happened in Import Pin Assignments.
#[derive(Debug, Clone)]
pub enum PinImportMsg {
    /// Import Pin Assignments… was chosen.
    ImportRequested,
    /// The file picked for an import started on `sheet` was read; `None`
    /// when the open dialog was cancelled.
    FileRead {
        sheet: PathBuf,
        picked: Option<PinFileRead>,
    },
    /// The part's reference field changed.
    PartChanged(String),
    /// A row's tick was pressed.
    RowToggled(PinRowKey),
    /// Apply in the preview.
    PreviewAccepted,
    /// Cancel, Esc or the close button of the preview.
    PreviewCancelled,
}

/// The open Import Pin Assignments preview.
#[derive(Debug, Clone)]
pub struct PinImportState {
    /// The sheet Import was started on: the active one then. Its project is
    /// the scope.
    pub sheet: PathBuf,
    /// The file read.
    pub file: PathBuf,
    pub parsed: PinFile,
    /// The reference of the part the file is for, as typed.
    pub part_ref: String,
    /// The rows whose tick is the opposite of the default (a new pin is
    /// ticked, a conflict is not).
    pub flipped: BTreeSet<PinRowKey>,
}

impl PinImportState {
    /// Whether Apply would label `row`: a new pin by default, a conflict
    /// only when ticked, a pin already carrying the net never.
    pub(crate) fn is_ticked(&self, row: &PinPlanRow) -> bool {
        let flipped = self.flipped.contains(&PinRowKey::of(row));
        match row.state {
            PinRowState::New => !flipped,
            PinRowState::Conflict { .. } => flipped,
            PinRowState::Same => false,
        }
    }

    /// The rows of `plan` Apply would label.
    pub(crate) fn ticked_rows<'p>(&self, plan: &'p PinPlan) -> Vec<&'p PinPlanRow> {
        plan.rows.iter().filter(|row| self.is_ticked(row)).collect()
    }
}

/// How a plan reads, for the preview's summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PinCounts {
    pub matched: usize,
    pub new: usize,
    pub same: usize,
    pub conflicts: usize,
    /// Assignments no pin of the part takes.
    pub unmatched: usize,
    /// Lines of the file that named a pin but no net.
    pub skipped: usize,
}

impl PinCounts {
    pub(crate) fn of(plan: &PinPlan, file: &PinFile) -> Self {
        let state = |wanted: fn(&PinRowState) -> bool| {
            plan.rows.iter().filter(|row| wanted(&row.state)).count()
        };
        Self {
            matched: plan.rows.len(),
            new: state(|s| matches!(s, PinRowState::New)),
            same: state(|s| matches!(s, PinRowState::Same)),
            conflicts: state(|s| matches!(s, PinRowState::Conflict { .. })),
            unmatched: plan.unmatched.len(),
            skipped: file.skipped.len(),
        }
    }
}

impl Signex {
    pub(crate) fn dispatch_pin_import(&mut self, msg: PinImportMsg) -> Task<Message> {
        match msg {
            PinImportMsg::ImportRequested => self.request_pin_import(),
            PinImportMsg::FileRead { sheet, picked } => self.pin_import_read(sheet, picked),
            PinImportMsg::PartChanged(text) => {
                self.change_pin_import_part(text);
                Task::none()
            }
            PinImportMsg::RowToggled(key) => {
                self.toggle_pin_import_row(key);
                Task::none()
            }
            PinImportMsg::PreviewAccepted => self.accept_pin_import(),
            PinImportMsg::PreviewCancelled => self.close_pin_import(),
        }
    }

    /// The preview's subtitle: the file's name.
    pub(crate) fn pin_import_subtitle(&self) -> Option<String> {
        let state = self.ui_state.pin_import.as_ref()?;
        let name = (state.file.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| state.file.display().to_string());
        Some(
            self.ui_state
                .i18n
                .message_plain(ids::PIN_IMPORT_SUBTITLE, &[("file", Arg::from(name))]),
        )
    }
}
