//! A row write never stores a datasheet pin whose PDF the library does not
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
//! The main case is a restored recovery copy: it keeps the row's pin but not
//! the staged bytes (`app/handlers/autosave_row.rs`).

use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_library::{ComponentRow, DatasheetRef, LibraryAdapter, LibraryError};

/// Refuse `row` when one of its documents pins a PDF the library behind
/// `adapter` does not hold, naming the file and the fix. Blocking IO (one
/// file check per pin): call from the write worker.
pub(super) fn refuse_missing_datasheet(
    adapter: &dyn LibraryAdapter,
    row: &ComponentRow,
) -> Result<(), LibraryError> {
    let library_file = adapter.library_file_path();
    for doc in row.documents() {
        let DatasheetRef::HashPinned { hash, filename } = &doc.source else {
            continue;
        };
        // A pinned mode with nothing uploaded yet points at no file.
        if hash.is_empty() {
            continue;
        }
        let held = library_file
            .and_then(|file| signex_library::datasheet_asset_path(file, hash))
            .is_some_and(|path| path.is_file());
        if !held {
            return Err(LibraryError::Backend(missing_reason(hash, filename)));
        }
    }
    Ok(())
}

/// The refusal: the file's name, or the start of its hash when the pin
/// has no name.
fn missing_reason(hash: &str, filename: &str) -> String {
    let file = if filename.trim().is_empty() {
        hash.chars().take(12).collect()
    } else {
        filename.to_string()
    };
    Translatable::new(ids::LIBRARY_DATASHEET_PIN_MISSING)
        .arg("file", file)
        .render_en_us()
}
