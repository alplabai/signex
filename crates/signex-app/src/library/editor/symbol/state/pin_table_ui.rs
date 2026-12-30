//! The Pin table document tab's own state (mockup row 122b): its filter, the
//! issues-only view, the ticked rows, the bulk edit fields and the Paste
//! rows draft. Session state of one editor, like the Properties panel's;
//! never saved, never undone. Reading pasted rows is pure and lives in
//! `crate::app::symbol_edit`, so the editor applies what the box showed and
//! `edit_symbol_pins` reads a sheet the same way.

use std::collections::BTreeSet;

use iced::widget::text_editor;
use signex_library::{PinDirection, PinOrientation};

use crate::app::symbol_edit::{
    DEFAULT_COLUMNS, PasteField, PasteMode, PastedRow, column_count, comma_lengths, field_at,
    read_mapped,
};

/// The Paste rows box while it is open.
#[derive(Debug, Clone)]
pub struct PasteDraft {
    pub content: text_editor::Content,
    /// What each column is read as, by column; a column past the end is
    /// read by its default.
    pub columns: Vec<PasteField>,
    pub mode: PasteMode,
}

impl Default for PasteDraft {
    fn default() -> Self {
        Self {
            content: text_editor::Content::new(),
            columns: DEFAULT_COLUMNS.to_vec(),
            mode: PasteMode::default(),
        }
    }
}

impl PartialEq for PasteDraft {
    fn eq(&self, other: &Self) -> bool {
        self.columns == other.columns
            && self.mode == other.mode
            && self.content.text() == other.content.text()
    }
}

impl PasteDraft {
    /// What column `index` is read as.
    pub fn field_of(&self, index: usize) -> PasteField {
        field_at(&self.columns, index)
    }

    /// How many columns the map shows: the widest pasted line, at least
    /// the default map's columns.
    pub fn column_count(&self) -> usize {
        column_count(&self.content.text())
    }

    /// The pasted rows, read through the column map.
    pub fn rows(&self) -> Vec<PastedRow> {
        read_mapped(&self.content.text(), &self.columns)
    }

    /// The box's length cells left out for a comma.
    pub fn comma_lengths(&self) -> usize {
        comma_lengths(&self.content.text(), &self.columns)
    }
}

/// The bulk edit bar: each field set is written to every ticked row; an
/// empty field keeps each row's value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BulkEdit {
    pub electrical: Option<PinDirection>,
    pub part: String,
    pub length: String,
    pub orientation: Option<PinOrientation>,
    pub hidden: Option<bool>,
}

/// The Pin table tab of one symbol editor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PinTableUi {
    pub filter: String,
    /// Show only the rows with an issue.
    pub issues_only: bool,
    /// The ticked rows, by pin index.
    pub checked: BTreeSet<usize>,
    pub bulk: BulkEdit,
    /// The Paste rows box, while open.
    pub paste: Option<PasteDraft>,
}

/// What the user did in the Pin table tab.
#[derive(Debug, Clone, PartialEq)]
pub enum PinTableMsg {
    FilterChanged(String),
    IssuesOnlyToggled,
    /// A row's tick box: the pin index and the new state.
    RowChecked(usize, bool),
    /// The header tick box: tick every listed row, or none.
    AllChecked(Vec<usize>, bool),
    BulkElectricalPicked(Option<PinDirection>),
    BulkPartChanged(String),
    BulkLengthChanged(String),
    BulkOrientationPicked(Option<PinOrientation>),
    BulkHiddenPicked(Option<bool>),
    /// Apply to selected: write the bulk fields to the ticked rows.
    BulkApplied,
    /// `+ Pin`: add a pin as a new row.
    AddPinPressed,
    DeleteSelectedPressed,
    /// `Paste rows…`: open the paste box, or close it.
    PasteToggled,
    PasteEdited(text_editor::Action),
    PasteColumnMapped(usize, PasteField),
    PasteModePicked(PasteMode),
    PasteCancelled,
    PasteApplied,
}

impl PinTableUi {
    /// Apply what changes this state. `false` when the message edits the
    /// symbol, which the caller does.
    pub fn apply(&mut self, msg: &PinTableMsg) -> bool {
        match msg {
            PinTableMsg::FilterChanged(query) => self.filter.clone_from(query),
            PinTableMsg::IssuesOnlyToggled => self.issues_only = !self.issues_only,
            PinTableMsg::RowChecked(idx, on) => {
                if *on {
                    self.checked.insert(*idx);
                } else {
                    self.checked.remove(idx);
                }
            }
            // Only the listed rows: a ticked row the filter hides keeps its tick.
            PinTableMsg::AllChecked(rows, on) => {
                if *on {
                    self.checked.extend(rows.iter().copied());
                } else {
                    for idx in rows {
                        self.checked.remove(idx);
                    }
                }
            }
            PinTableMsg::BulkElectricalPicked(v) => self.bulk.electrical = *v,
            PinTableMsg::BulkPartChanged(v) => self.bulk.part.clone_from(v),
            PinTableMsg::BulkLengthChanged(v) => self.bulk.length.clone_from(v),
            PinTableMsg::BulkOrientationPicked(v) => self.bulk.orientation = *v,
            PinTableMsg::BulkHiddenPicked(v) => self.bulk.hidden = *v,
            PinTableMsg::PasteToggled => {
                self.paste = match self.paste.take() {
                    Some(_) => None,
                    None => Some(PasteDraft::default()),
                };
            }
            PinTableMsg::PasteEdited(action) => {
                if let Some(paste) = self.paste.as_mut() {
                    paste.content.perform(action.clone());
                }
            }
            PinTableMsg::PasteColumnMapped(index, field) => {
                if let Some(paste) = self.paste.as_mut() {
                    let wanted = (*index + 1).max(paste.columns.len());
                    let defaults: Vec<PasteField> = (paste.columns.len()..wanted)
                        .map(|i| paste.field_of(i))
                        .collect();
                    paste.columns.extend(defaults);
                    paste.columns[*index] = *field;
                }
            }
            PinTableMsg::PasteModePicked(mode) => {
                if let Some(paste) = self.paste.as_mut() {
                    paste.mode = *mode;
                }
            }
            PinTableMsg::PasteCancelled => self.paste = None,
            PinTableMsg::BulkApplied
            | PinTableMsg::AddPinPressed
            | PinTableMsg::DeleteSelectedPressed
            | PinTableMsg::PasteApplied => return false,
        }
        true
    }

    /// Forget ticks of pins that are gone (an undo, a delete elsewhere).
    pub fn keep_checks_below(&mut self, pin_count: usize) {
        self.checked.retain(|idx| *idx < pin_count);
    }

    /// The pins at `removed` were deleted: drop their ticks and move every
    /// other tick to its pin's new index.
    pub fn forget_removed(&mut self, removed: &BTreeSet<usize>) {
        self.checked = self
            .checked
            .iter()
            .filter(|idx| !removed.contains(idx))
            .map(|idx| idx - removed.range(..*idx).count())
            .collect();
    }
}

#[cfg(test)]
#[path = "pin_table_ui_tests.rs"]
mod tests;
