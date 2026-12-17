//! The board's corner rule preference (#3495, Caner 2026-12-03): the corner
//! a board track run and a drag's stretched tracks bend by, once the user
//! picked one. One `prefs.json` key; missing means the board default, a
//! straight leg then a 45° leg. Wires keep their own rule, never saved.

use signex_types::corner::{CornerMode, CornerRule};

use super::*;

/// The `prefs.json` key of the board's corner rule.
pub const BOARD_CORNER_KEY: &str = "board_corner_mode";

/// The suffix a flipped rule's value carries (`45_end:flipped`).
const FLIPPED: &str = ":flipped";

/// The corner rule the user picked on a board, or `None` when none was
/// saved; a value this build cannot read reads as none and is left as it is.
pub fn read_board_corner_pref_from(json: Option<&serde_json::Value>) -> Option<CornerRule> {
    let value = json?.get(BOARD_CORNER_KEY)?.as_str()?;
    let (token, is_flipped) = match value.strip_suffix(FLIPPED) {
        Some(token) => (token, true),
        None => (value, false),
    };
    let mode = CornerMode::from_token(token)?;
    Some(CornerRule { mode, is_flipped })
}

/// The value [`read_board_corner_pref_from`] reads back as `rule`.
fn board_corner_value(rule: CornerRule) -> String {
    let flipped = if rule.is_flipped { FLIPPED } else { "" };
    format!("{}{flipped}", rule.mode.token())
}

/// Where an app saves the board's corner rule: the user's `prefs.json`, or
/// in a test a file of that app's own, so a test's save never reaches the
/// prefs file every test of the process shares (#3495).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardCornerStore {
    path: PathBuf,
}

impl BoardCornerStore {
    /// The store for the user's real `prefs.json`.
    pub fn user_prefs() -> Self {
        Self::at(prefs_path())
    }

    /// The store for an explicit prefs file.
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// The store an app boots with: the user's `prefs.json`; under the test
    /// redirect (`config_root::is_test_redirect_active`) a fresh file per
    /// app, since `prefs_path` is one file for the whole test process and
    /// tests run side by side in it.
    pub fn for_boot() -> Self {
        if crate::config_root::is_test_redirect_active() {
            Self::isolated_for_test()
        } else {
            Self::user_prefs()
        }
    }

    /// A prefs file no other app of the process writes or reads: a new
    /// folder per call, under the system temp folder (created by the first
    /// write).
    pub(crate) fn isolated_for_test() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "signex-test-board-corner-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        Self::at(dir.join("prefs.json"))
    }

    /// The prefs file this store writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Save `rule` here without clobbering other keys.
    pub fn write(&self, rule: CornerRule) {
        write_board_corner_pref_at(&self.path, rule)
    }
}

pub fn write_board_corner_pref_at(path: &Path, rule: CornerRule) {
    let value = serde_json::Value::String(board_corner_value(rule));
    update_prefs_json(path, BOARD_CORNER_KEY, |prefs| {
        prefs.insert(BOARD_CORNER_KEY.to_string(), value);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing, broken or unknown value reads as no saved choice, which a
    /// board routes as the 45° default.
    #[test]
    fn a_missing_or_garbage_value_reads_as_no_saved_corner() {
        assert_eq!(read_board_corner_pref_from(None), None);
        for raw in [
            r#"{}"#,
            r#"{"board_corner_mode": 90}"#,
            r#"{"board_corner_mode": "sideways"}"#,
            r#"{"board_corner_mode": ":flipped"}"#,
            r#"{"board_corner_mode": null}"#,
        ] {
            let json: serde_json::Value = serde_json::from_str(raw).unwrap();
            assert_eq!(read_board_corner_pref_from(Some(&json)), None, "{raw}");
        }
    }

    /// Every rule, flipped or not, reads back as written, and the write
    /// keeps the other keys.
    #[test]
    fn every_board_corner_round_trips_and_keeps_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r#"{"theme": "nord"}"#).unwrap();
        for mode in CornerMode::ALL {
            for is_flipped in [false, true] {
                let rule = CornerRule { mode, is_flipped };
                write_board_corner_pref_at(&path, rule);
                let json = read_prefs_json(&path);
                assert_eq!(read_board_corner_pref_from(json.as_ref()), Some(rule));
                let json = json.expect("prefs");
                assert_eq!(json["theme"], serde_json::json!("nord"));
            }
        }
    }
}
