//! Library-server origins the user confirmed (`scheme://host[:port]`), kept in
//! the user's `prefs.json` beside the other app settings.
//!
//! A library file can name any server. The token for a library is read from
//! the keychain only for an origin listed here, so a downloaded project cannot
//! make the app send it somewhere the user never agreed to.

use std::path::Path;

use super::prefs_file::update_prefs_json_checked;
use super::{prefs_path, read_prefs_json};

const CONFIRMED_ORIGINS_KEY: &str = "confirmed_library_origins";

/// The confirmed origins in `json`. A missing or malformed value, or an entry
/// that is not text, reads as fewer origins, never as an error: a fault in
/// the file can only ask the user again, not trust more.
pub fn read_confirmed_library_origins_from(json: Option<&serde_json::Value>) -> Vec<String> {
    json.and_then(|json| json.get(CONFIRMED_ORIGINS_KEY))
        .and_then(|value| value.as_array())
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.as_str())
                .filter(|entry| !entry.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn read_confirmed_library_origins_at(path: &Path) -> Vec<String> {
    read_confirmed_library_origins_from(read_prefs_json(path).as_ref())
}

/// Add `origin` to the confirmed list in `path`, keeping the other keys.
/// Returns whether the file was written.
pub(super) fn confirm_library_origin_at(path: &Path, origin: &str) -> bool {
    update_prefs_json_checked(path, CONFIRMED_ORIGINS_KEY, |prefs| {
        let mut origins =
            read_confirmed_library_origins_from(Some(&serde_json::Value::Object(prefs.clone())));
        if !origins.iter().any(|known| known == origin) {
            origins.push(origin.to_owned());
        }
        let entries = origins.into_iter().map(serde_json::Value::String).collect();
        prefs.insert(
            CONFIRMED_ORIGINS_KEY.to_string(),
            serde_json::Value::Array(entries),
        );
    })
}

/// The library-server origins the user confirmed. Blocking file read.
pub fn read_confirmed_library_origins() -> Vec<String> {
    read_confirmed_library_origins_at(&prefs_path())
}

/// Persist `origin` as confirmed in the user's `prefs.json`. Blocking file
/// write; returns whether it was written.
pub fn confirm_library_origin(origin: &str) -> bool {
    confirm_library_origin_at(&prefs_path(), origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_confirmed_origin_persists_once_and_keeps_other_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, br#"{"ui_font": "Roboto"}"#).expect("seed prefs");
        assert!(confirm_library_origin_at(&path, "https://lib.example"));
        assert!(confirm_library_origin_at(&path, "https://lib.example"));
        assert!(confirm_library_origin_at(&path, "http://127.0.0.1:8080"));
        assert_eq!(
            read_confirmed_library_origins_at(&path),
            vec!["https://lib.example", "http://127.0.0.1:8080"]
        );
        let json = read_prefs_json(&path).expect("prefs");
        assert_eq!(json["ui_font"], "Roboto");
    }

    #[test]
    fn a_malformed_list_reads_as_no_confirmed_origins() {
        let json = serde_json::json!({ CONFIRMED_ORIGINS_KEY: "https://lib.example" });
        assert!(read_confirmed_library_origins_from(Some(&json)).is_empty());
        let json = serde_json::json!({ CONFIRMED_ORIGINS_KEY: [1, null, "", "https://a.example"] });
        assert_eq!(
            read_confirmed_library_origins_from(Some(&json)),
            vec!["https://a.example"]
        );
        assert!(read_confirmed_library_origins_from(None).is_empty());
    }
}
