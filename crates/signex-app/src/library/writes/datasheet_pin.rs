//! A row write never adds a datasheet pin whose PDF the library does not
//! hold (#3262).
//!
//! Every row save of this app goes through [`super::row_edit_task`]: the
//! Component Preview's Save, its part of a Save All (from the menu, a
//! command or a quit), the Edit Component modal, a browser cell edit and a
//! primitive bind. The task runs this check on its worker before the row is
//! written. The PDFs a save stages are stored before its row write starts,
//! so a staged PDF and one already in the library are the same case here:
//! the file sits beside the library at `assets/datasheets/<hash>.pdf`. A
//! library that keeps no files beside it holds no PDF at all.
//!
//! Only a pin that is new or changed versus the stored row is refused, like
//! the SPICE model guard (`sim_model::refuse_missing_model`). A pin the
//! stored row already has is saved as it is, with a warning naming the
//! missing PDF, so a row that was already dangling can still be edited.
//!
//! The main case is a restored recovery copy: it keeps the row's pin but not
//! the staged bytes (`app/handlers/autosave_row.rs`), so its pin is new.

use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_library::{ComponentRow, DatasheetRef, LibraryAdapter, LibraryError};

/// Refuse `row` when one of its documents pins a PDF the library behind
/// `adapter` does not hold and `stored` (the row as stored, if any) does not
/// pin it already, naming the file and the fix. `Ok` carries the warnings
/// for the missing PDFs the stored row already pinned, to log once the row
/// is written. Blocking IO (one file check per pin): call from the write
/// worker.
pub(super) fn refuse_missing_datasheet(
    adapter: &dyn LibraryAdapter,
    stored: Option<&ComponentRow>,
    row: &ComponentRow,
) -> Result<Vec<String>, LibraryError> {
    let library_file = adapter.library_file_path();
    let stored_pins = stored.map(pins).unwrap_or_default();
    let mut kept = Vec::new();
    for (hash, filename) in pins(row) {
        let held = library_file
            .and_then(|file| signex_library::datasheet_asset_path(file, &hash))
            .is_some_and(|path| path.is_file());
        if held {
            continue;
        }
        let file = display_name(&hash, &filename);
        if !stored_pins.iter().any(|(pin, _)| *pin == hash) {
            return Err(LibraryError::Backend(
                Translatable::new(ids::LIBRARY_DATASHEET_PIN_MISSING)
                    .arg("file", file)
                    .render_en_us(),
            ));
        }
        kept.push(
            Translatable::new(ids::LIBRARY_DATASHEET_PIN_MISSING_KEPT)
                .arg("file", file)
                .render_en_us(),
        );
    }
    Ok(kept)
}

/// `(hash, filename)` of every document of `row` that pins a PDF. A pinned
/// mode with nothing uploaded yet points at no file and is left out.
fn pins(row: &ComponentRow) -> Vec<(String, String)> {
    row.documents()
        .into_iter()
        .filter_map(|doc| match doc.source {
            DatasheetRef::HashPinned { hash, filename } if !hash.is_empty() => {
                Some((hash, filename))
            }
            _ => None,
        })
        .collect()
}

/// The file's name, or the start of its hash when the pin has no name.
fn display_name(hash: &str, filename: &str) -> String {
    if filename.trim().is_empty() {
        hash.chars().take(12).collect()
    } else {
        filename.to_string()
    }
}
