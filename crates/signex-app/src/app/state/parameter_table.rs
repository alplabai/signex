//! Transient state of the Parameter Manager table.
//!
//! Cell text is never held here: every keystroke is written to the document
//! at once, and the engine folds the keystrokes of one cell into one undo
//! step, so no typed text lives outside the document. The session keeps
//! only each edited cell's value from before its first edit, for the
//! changed-cell marks and Revert changes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::app::contracts::ParameterScope;

#[derive(Debug, Clone, Default)]
pub struct ParameterTableState {
    /// The sheet the last cell edit went to; a different sheet ends the
    /// cell-typing run.
    pub run_path: Option<PathBuf>,
    /// Name typed into the "new parameter" box.
    pub new_key: String,
    /// Case-insensitive row filter over reference / value / footprint.
    pub filter: String,
    /// The header's Active sheet / All sheets switch; Active sheet on every
    /// opening (Caner 2026-11-25).
    pub scope: ParameterScope,
    /// The cells edited since the dialog opened. Cleared on open and close.
    pub session: ParameterSession,
    /// The parameter column whose header the pointer is over: its remove
    /// button shows only then.
    pub hovered_column: Option<String>,
    /// The focused cell: drawn as an open input, its row tinted (mockup
    /// row 70).
    pub editing: Option<ParameterCell>,
    /// The closed project sheets All sheets lists, read from disk in a task
    /// (Caner 2026-11-25).
    pub closed: ClosedParameterSheets,
}

/// The closed sheets of the active sheet's project, as read for All sheets.
/// They are listed and exported read-only; an edit that reaches one opens it
/// first (`handlers::parameter_closed_sheets`).
#[derive(Debug, Clone, Default)]
pub struct ClosedParameterSheets {
    /// Moved on with every read; a read that lands under an older one is
    /// dropped.
    pub generation: u64,
    /// A read is on its way.
    pub reading: bool,
    /// The closed pages of the active sheet's project the copies are kept
    /// for: those of the last read, less any that opened since.
    pub pages: Vec<PathBuf>,
    /// Each sheet that was read, by path.
    pub sheets: ClosedSheetCopies,
}

/// Closed sheets as read from disk, by path, shared with the read's message.
pub type ClosedSheetCopies =
    std::sync::Arc<Vec<(PathBuf, signex_types::schematic::SchematicSheet)>>;

impl ParameterTableState {
    /// Whether the focused cell is in the row of `symbol` on `sheet`.
    pub fn is_editing_row(&self, sheet: &Path, symbol: uuid::Uuid) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|cell| cell.symbol == symbol && cell.sheet.as_deref() == Some(sheet))
    }
}

/// One cell of the table: a parameter of a symbol on a sheet.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParameterCell {
    pub sheet: Option<PathBuf>,
    pub symbol: uuid::Uuid,
    pub key: String,
}

/// The cells edited in this opening of the dialog, each with its value from
/// before the first edit (`None`: the symbol had no such parameter).
#[derive(Debug, Clone, Default)]
pub struct ParameterSession {
    originals: BTreeMap<ParameterCell, Option<String>>,
}

impl ParameterSession {
    /// Note an edit of `cell`; only the first edit's `before` is kept.
    pub fn record(&mut self, cell: ParameterCell, before: Option<String>) {
        self.originals.entry(cell).or_insert(before);
    }

    /// Move the edited cells `from` of `parts` (sheet, symbol) to the
    /// column `to`, after a rename (#4070): Revert changes then restores
    /// their values under the new name.
    pub fn rename_key(&mut self, parts: &[(PathBuf, uuid::Uuid)], from: &str, to: &str) {
        let moved: Vec<ParameterCell> = (self.originals.keys())
            .filter(|cell| cell.key == from)
            .filter(|cell| (parts.iter()).any(|(sheet, symbol)| cell.is_at(sheet, *symbol, from)))
            .cloned()
            .collect();
        for cell in moved {
            if let Some(before) = self.originals.remove(&cell) {
                let key = to.to_string();
                self.originals.insert(ParameterCell { key, ..cell }, before);
            }
        }
    }

    /// The edited cells of `sheet` with their original values.
    pub fn cells_on<'a>(
        &'a self,
        sheet: Option<&'a Path>,
    ) -> impl Iterator<Item = (&'a ParameterCell, &'a Option<String>)> + 'a {
        self.originals
            .iter()
            .filter(move |(cell, _)| cell.sheet.as_deref() == sheet)
    }

    /// The value `cell` had before its first edit this session; `None` when
    /// it was not edited.
    pub fn original(&self, cell: &ParameterCell) -> Option<&Option<String>> {
        self.originals.get(cell)
    }

    /// [`Self::original`] of the cell `key` of `symbol` on `sheet`, for the
    /// table's cells: the session holds only the cells typed into this
    /// opening, so a scan of them costs less than a key built per cell.
    pub fn original_at(
        &self,
        sheet: &Path,
        symbol: uuid::Uuid,
        key: &str,
    ) -> Option<&Option<String>> {
        self.originals
            .iter()
            .find(|(cell, _)| cell.is_at(sheet, symbol, key))
            .map(|(_, before)| before)
    }
}

impl ParameterCell {
    /// Whether this is the cell `key` of `symbol` on `sheet`.
    pub fn is_at(&self, sheet: &Path, symbol: uuid::Uuid, key: &str) -> bool {
        self.symbol == symbol && self.key == key && self.sheet.as_deref() == Some(sheet)
    }
}
