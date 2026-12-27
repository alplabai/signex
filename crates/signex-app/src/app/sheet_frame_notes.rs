//! What Messages says once when a sheet opens whose frame settings hold a
//! value this build cannot use as written (#4304): the file, the setting,
//! the value and the value in use. The value is kept and a save writes it
//! back; the domain decides what is unread
//! (`SchematicSheet::unread_frame_values`).

use std::path::Path;

use signex_i18n::{Arg, I18n, ids};
use signex_types::schematic::SchematicSheet;

/// Write the frame notes of `sheet`, opened from `path`, to Messages. A line
/// is kept whole: its value and the value in use come after the file name,
/// past the 160-byte cut of a plain line.
pub(crate) fn report(path: &Path, sheet: &SchematicSheet, i18n: &I18n) {
    for line in sheet_lines(path, sheet, i18n) {
        crate::diagnostics::log_worded_warning(line);
    }
}

/// One Messages line per frame setting of `sheet` whose stored value is
/// kept unread, in written order.
pub(crate) fn sheet_lines(path: &Path, sheet: &SchematicSheet, i18n: &I18n) -> Vec<String> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    sheet
        .unread_frame_values()
        .into_iter()
        .map(|unread| {
            let args = [
                ("file", Arg::from(file.to_string())),
                ("setting", Arg::from(unread.key.to_string())),
                ("value", Arg::from(unread.stored)),
                ("used", Arg::from(unread.in_use)),
            ];
            i18n.message_plain(ids::PROPERTIES_FRAME_UNREAD_ON_OPEN, &args)
        })
        .collect()
}

#[cfg(test)]
#[path = "sheet_frame_notes_tests.rs"]
mod tests;
