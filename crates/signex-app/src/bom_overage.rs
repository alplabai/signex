//! The BOM Studio tab's Overage kept per project (#2793): the `bom_overage`
//! key of the user's `prefs.json`, one whole number of hundredths of a
//! percent per project file (200 is 2 %), beside the Build quantity of
//! [`crate::bom_boards`]. The project file never carries it. A loose sheet
//! keeps nothing, and the default, 2 %, is not stored. An entry this build
//! cannot read is left as it is and reads as the default.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value, json};
use signex_output::bom::studio::Overage;

/// The `prefs.json` key.
pub const PREFS_KEY: &str = "bom_overage";

/// What a project without an entry uses: 2 %.
pub const DEFAULT: Overage = Overage::percent(2);

/// Where the kept overages are written. The production store is
/// [`PrefsBomOverageStore`]; tests substitute a recorder. Blocking: the app
/// calls it from a `Task`, never inside `update`.
pub trait BomOverageStore: Send + Sync {
    fn write(&self, value: &Value) -> Result<(), String>;
}

/// Writes the kept overages into `prefs.json`, keeping every other setting
/// (an atomic write under the prefs IO lock).
pub struct PrefsBomOverageStore {
    path: PathBuf,
}

impl PrefsBomOverageStore {
    /// The store for the user's real `prefs.json`.
    pub fn user_prefs() -> Self {
        Self {
            path: crate::fonts::prefs_file_path(),
        }
    }

    /// The store for the preferences file at `path`.
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }
}

impl BomOverageStore for PrefsBomOverageStore {
    fn write(&self, value: &Value) -> Result<(), String> {
        crate::fonts::write_prefs_key(&self.path, PREFS_KEY, value.clone())
    }
}

/// The kept overages by project file, and where they are written.
pub struct BomOverageState {
    /// The key's entries as read and as changed this session, raw, so an
    /// entry this build cannot read survives a rewrite.
    pub kept: Map<String, Value>,
    pub store: Arc<dyn BomOverageStore>,
}

impl BomOverageState {
    /// The state a launch starts with: the kept overages read from `prefs`
    /// (its whole JSON), written back through `store`.
    pub fn boot(prefs: Option<&Value>, store: Arc<dyn BomOverageStore>) -> Self {
        let raw = prefs
            .and_then(|prefs| prefs.get(PREFS_KEY))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        // The same key spelling as the Boards quantity: `/` separators.
        let kept = raw
            .into_iter()
            .map(|(key, value)| (key.replace('\\', "/"), value))
            .collect();
        Self { kept, store }
    }

    /// The overage kept for `project`; 2 % when none is kept or the entry
    /// is not a whole number.
    pub fn overage_for(&self, project: &Path) -> Overage {
        self.kept
            .get(&crate::bom_boards::project_key(project))
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .map_or(DEFAULT, Overage::from_basis_points)
    }

    /// Keep `overage` for `project` (the default removes the entry). The
    /// key's whole new value to write, or `None` when nothing changed.
    pub fn keep(&mut self, project: &Path, overage: Overage) -> Option<Value> {
        let key = crate::bom_boards::project_key(project);
        let changed = if overage == DEFAULT {
            self.kept.remove(&key).is_some()
        } else {
            let value = json!(overage.basis_points());
            self.kept.insert(key, value.clone()) != Some(value)
        };
        changed.then(|| Value::Object(self.kept.clone()))
    }
}

/// The overage a text box holds: a percentage with at most two decimals,
/// from 0 to 100 %. `None` for text that is none (the box keeps what was
/// typed and the overage stays as it was).
pub fn parse_percent(text: &str) -> Option<Overage> {
    let typed = text.trim().trim_end_matches('%').trim();
    let value = typed.replace(',', ".").parse::<f64>().ok()?;
    if !value.is_finite() || !(0.0..=100.0).contains(&value) {
        return None;
    }
    // Hundredths of a percent, rounded: 2.25 is 225.
    Some(Overage::from_basis_points((value * 100.0).round() as u32))
}

/// The text a box shows for `overage`: whole percent, or with decimals.
pub fn percent_text(overage: Overage) -> String {
    overage.label().trim_end_matches(" %").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Recorder(Mutex<Vec<Value>>);

    impl BomOverageStore for Recorder {
        fn write(&self, value: &Value) -> Result<(), String> {
            self.0.lock().expect("recorder").push(value.clone());
            Ok(())
        }
    }

    fn state(prefs: Option<&Value>) -> BomOverageState {
        BomOverageState::boot(prefs, Arc::new(Recorder(Mutex::new(Vec::new()))))
    }

    #[test]
    fn a_project_without_an_entry_reads_two_percent() {
        let prefs = json!({ "bom_overage": {
            "/w/a/A.snxprj": 350,
            "/w/c/C.snxprj": "much",
        }});
        let kept = state(Some(&prefs));
        assert_eq!(
            kept.overage_for(Path::new("/w/a/A.snxprj")),
            Overage::from_basis_points(350)
        );
        assert_eq!(kept.overage_for(Path::new("/w/c/C.snxprj")), DEFAULT);
        assert_eq!(kept.overage_for(Path::new("/w/d/D.snxprj")), DEFAULT);
        assert_eq!(state(None).overage_for(Path::new("/w/a/A.snxprj")), DEFAULT);
    }

    #[test]
    fn keeping_writes_the_whole_key_and_the_default_is_not_stored() {
        let prefs = json!({ "bom_overage": { "/w/c/C.snxprj": "much" } });
        let mut kept = state(Some(&prefs));
        let a = Path::new("/w/a/A.snxprj");
        let written = kept
            .keep(a, Overage::percent(5))
            .expect("a change is written");
        assert_eq!(
            written,
            json!({ "/w/a/A.snxprj": 500, "/w/c/C.snxprj": "much" })
        );
        assert_eq!(kept.keep(a, Overage::percent(5)), None);
        // No overage at all is not the default: it is stored.
        assert_eq!(
            kept.keep(a, Overage::NONE),
            Some(json!({ "/w/a/A.snxprj": 0, "/w/c/C.snxprj": "much" }))
        );
        assert_eq!(kept.overage_for(a), Overage::NONE);
        assert_eq!(
            kept.keep(a, DEFAULT),
            Some(json!({ "/w/c/C.snxprj": "much" }))
        );
        assert_eq!(kept.keep(a, DEFAULT), None);
    }

    #[test]
    fn what_is_written_reads_back_through_prefs_json() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("prefs.json");
        std::fs::write(&file, "{}").expect("seed prefs");
        let store = PrefsBomOverageStore::at(file.clone());
        let mut kept = state(None);
        let project = Path::new("/w/a/A.snxprj");
        let value = kept
            .keep(project, Overage::from_basis_points(250))
            .expect("kept");
        store.write(&value).expect("written");
        let prefs: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("json");
        let again = state(Some(&prefs));
        assert_eq!(again.overage_for(project), Overage::from_basis_points(250));
    }

    #[test]
    fn a_percentage_text_is_read_to_hundredths() {
        assert_eq!(parse_percent("2"), Some(Overage::percent(2)));
        assert_eq!(
            parse_percent(" 2,5 % "),
            Some(Overage::from_basis_points(250))
        );
        assert_eq!(parse_percent("2.25"), Some(Overage::from_basis_points(225)));
        assert_eq!(parse_percent("0"), Some(Overage::NONE));
        assert_eq!(parse_percent("-1"), None);
        assert_eq!(parse_percent("101"), None);
        assert_eq!(parse_percent("two"), None);
        assert_eq!(parse_percent(""), None);
    }

    #[test]
    fn the_text_of_an_overage_has_no_percent_sign() {
        assert_eq!(percent_text(Overage::percent(2)), "2");
        assert_eq!(percent_text(Overage::from_basis_points(250)), "2.5");
        assert_eq!(percent_text(Overage::from_basis_points(225)), "2.25");
    }
}
