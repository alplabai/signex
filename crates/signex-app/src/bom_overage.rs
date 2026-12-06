//! The BOM Studio tab's Overage kept per project (#2793): the `bom_overage`
//! key of the user's `prefs.json`, one whole number of hundredths of a
//! percent per project file (200 is 2 %), beside the Build quantity of
//! [`crate::bom_boards`]. The project file never carries it, so it is not
//! shared through git. A loose sheet keeps nothing, and the default, 2 %, is
//! not stored. An entry this build cannot read reads as the default.
//!
//! A line's own overage (decision 15) is kept in the same entry: a project
//! with line overrides is `{"project": 250, "lines": {"<line id>": 500}}`
//! (`project` is left out while it is the default); one without is the bare
//! number or nothing, as before.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value, json};
use signex_output::bom::studio::Overage;

/// The `prefs.json` key.
pub const PREFS_KEY: &str = "bom_overage";

/// The project's own overage in an entry that also holds line overrides.
const PROJECT_FIELD: &str = "project";
/// The line overrides of an entry, by line id.
const LINES_FIELD: &str = "lines";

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

    /// Keep `overage` for `project` (the default removes the entry). The
    /// key's whole new value to write, or `None` when nothing changed. The
    /// project's line overrides stay.
    pub fn keep(&mut self, project: &Path, overage: Overage) -> Option<Value> {
        let key = crate::bom_boards::project_key(project);
        let lines = self.kept.get(&key).and_then(lines_part).cloned();
        let value = (overage != DEFAULT).then(|| json!(overage.basis_points()));
        self.set_entry(key, value, lines.unwrap_or_default())
    }

    /// Keep `overage` for the line `line` of `project`, or, with `None`,
    /// take the override away so the line follows the project again. The
    /// project's own overage stays. The key's whole new value to write, or
    /// `None` when nothing changed.
    pub fn keep_line(
        &mut self,
        project: &Path,
        line: &str,
        overage: Option<Overage>,
    ) -> Option<Value> {
        let key = crate::bom_boards::project_key(project);
        let entry = self.kept.get(&key);
        let value = entry.and_then(project_part).cloned();
        let mut lines = entry.and_then(lines_part).cloned().unwrap_or_default();
        match overage {
            Some(overage) => lines.insert(line.to_string(), json!(overage.basis_points())),
            None => lines.remove(line),
        };
        self.set_entry(key, value, lines)
    }

    /// Store the entry of `key` made of the project's `value` and its line
    /// overrides, in the shortest form: nothing, the bare number, or the
    /// object with `lines`.
    fn set_entry(
        &mut self,
        key: String,
        value: Option<Value>,
        lines: Map<String, Value>,
    ) -> Option<Value> {
        let entry = if lines.is_empty() {
            value
        } else {
            let mut both = Map::new();
            if let Some(value) = value {
                both.insert(PROJECT_FIELD.to_string(), value);
            }
            both.insert(LINES_FIELD.to_string(), Value::Object(lines));
            Some(Value::Object(both))
        };
        let changed = self.kept.get(&key) != entry.as_ref();
        match entry {
            Some(entry) => self.kept.insert(key, entry),
            None => self.kept.remove(&key),
        };
        changed.then(|| Value::Object(self.kept.clone()))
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
    fn a_line_override_is_set_cleared_and_leaves_the_project_overage_alone() {
        let mut kept = state(None);
        let a = Path::new("/w/a/A.snxprj");
        // The project's own overage first, then a line's.
        assert!(kept.keep(a, Overage::percent(5)).is_some());
        let written = kept
            .keep_line(a, "mpn:P-1", Some(Overage::percent(8)))
            .expect("a change is written");
        assert_eq!(
            written,
            json!({ "/w/a/A.snxprj": { "project": 500, "lines": { "mpn:P-1": 800 } } })
        );
        assert_eq!(kept.overage_for(a), Overage::percent(5));
        assert_eq!(
            kept.line_overages_for(a),
            BTreeMap::from([("mpn:P-1".to_string(), Overage::percent(8))])
        );
        // The same value again changes nothing.
        assert_eq!(
            kept.keep_line(a, "mpn:P-1", Some(Overage::percent(8))),
            None
        );
        // A change of the project's overage keeps the line's.
        let written = kept.keep(a, DEFAULT).expect("a change is written");
        assert_eq!(
            written,
            json!({ "/w/a/A.snxprj": { "lines": { "mpn:P-1": 800 } } })
        );
        assert_eq!(kept.overage_for(a), DEFAULT);
        // Clearing the line leaves nothing stored for the project.
        let written = kept
            .keep_line(a, "mpn:P-1", None)
            .expect("a change is written");
        assert_eq!(written, json!({}));
        assert!(kept.line_overages_for(a).is_empty());
        assert_eq!(kept.keep_line(a, "mpn:P-1", None), None);
    }

    #[test]
    fn a_line_override_beside_a_bare_project_number_reads_back_through_prefs_json() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("prefs.json");
        std::fs::write(&file, "{}").expect("seed prefs");
        let store = PrefsBomOverageStore::at(file.clone());
        let project = Path::new("/w/a/A.snxprj");
        // A bare number from an earlier session gains a line override.
        let prefs = json!({ "bom_overage": { "/w/a/A.snxprj": 350 } });
        let mut kept = state(Some(&prefs));
        let value = kept
            .keep_line(project, "lib/p1b", Some(Overage::from_basis_points(125)))
            .expect("kept");
        store.write(&value).expect("written");
        let reread: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).expect("read")).expect("json");
        let again = state(Some(&reread));
        assert_eq!(again.overage_for(project), Overage::from_basis_points(350));
        assert_eq!(
            again.line_overages_for(project),
            BTreeMap::from([("lib/p1b".to_string(), Overage::from_basis_points(125))])
        );
        // A line override that is no number reads as none.
        let odd = json!({ "bom_overage": { "/w/a/A.snxprj": { "lines": { "x": "much" } } } });
        assert!(state(Some(&odd)).line_overages_for(project).is_empty());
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
