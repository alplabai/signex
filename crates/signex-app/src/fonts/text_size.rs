//! The Text size preference's `prefs.json` key (#4084), read and written
//! like the interface scale's (`misc.rs`, #1228).

use super::*;

/// The `prefs.json` key of the text size, a whole number of px.
pub const TEXT_SIZE_KEY: &str = "text_size";

/// Read the text size. Missing is 12; an out-of-range value is clamped and
/// a malformed one falls back to 12, both reported to the Messages panel.
pub fn read_text_size_pref() -> u8 {
    read_text_size_pref_at(&prefs_path())
}

pub fn read_text_size_pref_at(path: &Path) -> u8 {
    read_text_size_pref_from(read_prefs_json(path).as_ref(), path)
}

/// [`read_text_size_pref_at`] over an already-parsed `json`; `path` only
/// names the file in the warning.
pub fn read_text_size_pref_from(json: Option<&serde_json::Value>, path: &Path) -> u8 {
    let read = crate::text_size::parse_text_size(json.and_then(|j| j.get(TEXT_SIZE_KEY)));
    if let Some(problem) = &read.problem {
        crate::diagnostics::log_warning(format!("{}: {problem}", path.display()));
    }
    read.px
}

pub fn write_text_size_pref(px: u8) {
    write_text_size_pref_at(&prefs_path(), px)
}

pub fn write_text_size_pref_at(path: &Path, px: u8) {
    write_pref_value(
        path,
        TEXT_SIZE_KEY,
        serde_json::json!(crate::text_size::clamp_px(px)),
    )
}
