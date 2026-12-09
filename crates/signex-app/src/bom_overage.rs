//! The BOM Studio overages a build before #3715 kept in the user's
//! `prefs.json`, read once to move them into the project, plus the overage
//! text helpers. The project file keeps them now (`bom_overage` and each
//! line's `overage`, DECISIONS 2026-12-09); nothing writes this key any
//! more except to cut a project's entry down to what the project could not
//! take, after the move was saved.
//!
//! The old `bom_overage` key held one entry per project file: the bare
//! number of hundredths of a percent (200 is 2 %), or, with line overrides,
//! `{"project": 250, "lines": {"<line id>": 500}}` (`project` left out at
//! the default). An entry this build cannot read reads as the default.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value};
use signex_output::bom::studio::Overage;

use crate::app::ProjectId;
use crate::bom_boards::MovedEntry;

/// The `prefs.json` key.
pub const PREFS_KEY: &str = "bom_overage";

/// The project's own overage in an entry that also holds line overrides.
pub(crate) const PROJECT_FIELD: &str = "project";
/// The line overrides of an entry, by line id.
pub(crate) const LINES_FIELD: &str = "lines";

/// What a project without an overage of its own uses: 2 %.
pub const DEFAULT: Overage = Overage::percent(2);

/// Where the key is rewritten when a moved entry is dropped. The production
/// store is [`PrefsBomOverageStore`]; tests substitute a recorder.
/// Blocking: the app calls it from a `Task`, never inside `update`.
pub trait BomOverageStore: Send + Sync {
    fn write(&self, value: &Value) -> Result<(), String>;
}

/// Writes the key into `prefs.json`, keeping every other setting (an atomic
/// write under the prefs IO lock).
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

/// The overages `prefs.json` still keeps, by project file.
pub struct BomOverageState {
    /// The key's entries as read, raw, so an entry this build cannot read
    /// survives a rewrite.
    pub kept: Map<String, Value>,
    pub store: Arc<dyn BomOverageStore>,
    /// The projects whose entry was moved into the project this session:
    /// cut down to its leftover after the project's next save.
    pub moved: HashMap<ProjectId, MovedEntry>,
    /// The cuts being written, by entry key: `kept` takes one only once
    /// its write landed, so a failed write leaves it as read.
    pub writing: BTreeMap<String, Option<Value>>,
}

impl BomOverageState {
    /// The state a launch starts with: the kept overages read from `prefs`
    /// (its whole JSON), rewritten through `store`.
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
        Self {
            kept,
            store,
            moved: HashMap::new(),
            writing: BTreeMap::new(),
        }
    }

    /// The overage kept for `project`; 2 % when none is kept or the entry
    /// is not a whole number.
    pub fn overage_for(&self, project: &Path) -> Overage {
        self.kept
            .get(&crate::bom_boards::project_key(project))
            .and_then(project_part)
            .and_then(basis_points)
            .map_or(DEFAULT, Overage::from_basis_points)
    }

    /// The overages kept for single lines of `project`, by line id. A line
    /// override that is not a whole number is left out.
    pub fn line_overages_for(&self, project: &Path) -> BTreeMap<String, Overage> {
        self.kept
            .get(&crate::bom_boards::project_key(project))
            .and_then(lines_part)
            .into_iter()
            .flatten()
            .filter_map(|(line, value)| {
                Some((
                    line.clone(),
                    Overage::from_basis_points(basis_points(value)?),
                ))
            })
            .collect()
    }

    /// Drop the entry under `key`. The key's whole new value to write, or
    /// `None` when there was none; every other entry stays as read.
    pub fn forget(&mut self, key: &str) -> Option<Value> {
        self.keep_only(key, None)
    }

    /// Cut the entry under `key` down to `leftover`
    /// ([`crate::bom_boards::keep_only`]).
    pub fn keep_only(&mut self, key: &str, leftover: Option<Value>) -> Option<Value> {
        crate::bom_boards::keep_only(&mut self.kept, key, leftover)
    }
}

/// A project's own overage in its entry: the entry itself when it is a bare
/// number, else the object's `project` field.
fn project_part(entry: &Value) -> Option<&Value> {
    match entry {
        Value::Object(fields) => fields.get(PROJECT_FIELD),
        other => Some(other),
    }
}

/// The line overrides in a project's entry.
fn lines_part(entry: &Value) -> Option<&Map<String, Value>> {
    entry.get(LINES_FIELD).and_then(Value::as_object)
}

/// A whole number of hundredths of a percent.
fn basis_points(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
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
    use serde_json::json;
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
    fn forgetting_writes_the_whole_key_and_leaves_other_entries_alone() {
        let prefs = json!({ "bom_overage": {
            "/w/a/A.snxprj": { "project": 500, "lines": { "mpn:P-1": 800 } },
            "/w/c/C.snxprj": "much",
        }});
        let mut kept = state(Some(&prefs));
        assert_eq!(
            kept.forget("/w/a/A.snxprj"),
            Some(json!({ "/w/c/C.snxprj": "much" }))
        );
        assert_eq!(kept.overage_for(Path::new("/w/a/A.snxprj")), DEFAULT);
        assert_eq!(kept.forget("/w/a/A.snxprj"), None, "nothing left to drop");
    }

    #[test]
    fn what_is_forgotten_reads_back_through_prefs_json() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("prefs.json");
        let seeded = json!({
            "theme": "dark",
            "bom_overage": { "/w/a/A.snxprj": 250, "/w/b/B.snxprj": 400 },
        });
        std::fs::write(&file, seeded.to_string()).expect("seed prefs");
        let store = PrefsBomOverageStore::at(file.clone());
        let mut kept = state(Some(&seeded));
        let value = kept.forget("/w/a/A.snxprj").expect("dropped");
        store.write(&value).expect("written");
        let prefs: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("json");
        assert_eq!(prefs["theme"], "dark", "every other setting stays");
        let again = state(Some(&prefs));
        assert_eq!(again.overage_for(Path::new("/w/a/A.snxprj")), DEFAULT);
        assert_eq!(
            again.overage_for(Path::new("/w/b/B.snxprj")),
            Overage::from_basis_points(400)
        );
    }

    #[test]
    fn line_overrides_are_read_beside_the_project_overage() {
        let prefs = json!({ "bom_overage": {
            "/w/a/A.snxprj": { "project": 500, "lines": { "mpn:P-1": 800 } },
            "/w/b/B.snxprj": { "lines": { "lib/p1b": 125, "x": "much" } },
        }});
        let kept = state(Some(&prefs));
        let a = Path::new("/w/a/A.snxprj");
        assert_eq!(kept.overage_for(a), Overage::percent(5));
        assert_eq!(
            kept.line_overages_for(a),
            BTreeMap::from([("mpn:P-1".to_string(), Overage::percent(8))])
        );
        let b = Path::new("/w/b/B.snxprj");
        assert_eq!(kept.overage_for(b), DEFAULT, "`project` left out");
        assert_eq!(
            kept.line_overages_for(b),
            BTreeMap::from([("lib/p1b".to_string(), Overage::from_basis_points(125))]),
            "a line override that is no number reads as none"
        );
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
