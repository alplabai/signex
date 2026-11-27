//! Notebook ▸ Python cells in `prefs.json`, under one key: read at start,
//! written off the UI thread whenever Save or a run answer changes them.

use iced::Task;

use super::state::CellPrefs;
use crate::app::Message;

pub use crate::fonts::NOTEBOOK_CELLS_KEY as KEY;

/// The preferences in `prefs`; the defaults when the key is missing or not
/// one this build reads. The time limits are held to their range.
pub fn from_prefs(prefs: Option<&serde_json::Value>) -> CellPrefs {
    let read = prefs
        .and_then(|prefs| prefs.get(KEY))
        .and_then(|value| serde_json::from_value::<CellPrefs>(value.clone()).ok())
        .unwrap_or_default();
    let limits = read.limits();
    CellPrefs {
        cell_seconds: limits.cell_seconds,
        run_seconds: limits.run_seconds,
        ..read
    }
}

/// Write `prefs` to `prefs.json` off the UI thread.
pub fn write(prefs: &CellPrefs) -> Task<Message> {
    let value = serde_json::to_value(prefs).unwrap_or(serde_json::Value::Null);
    crate::fonts::background_pref_write(KEY, move || {
        crate::fonts::write_notebook_cells_pref(value);
    })
}
