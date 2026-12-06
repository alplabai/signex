//! The BOM export dialog's Boards quantity kept per project (#3463): the
//! `bom_boards` key of the user's `prefs.json`, one whole number per project
//! file, so a re-export prices the same build. The project file never
//! carries it, so `.snxprj` does not change. A loose sheet keeps nothing,
//! and 1 (the default) is not stored. An entry this build cannot read is
//! left as it is and reads as 1.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value, json};

/// The `prefs.json` key.
pub const PREFS_KEY: &str = "bom_boards";

/// Where the kept quantities are written. The production store is
/// [`PrefsBomBoardsStore`]; tests substitute a recorder. Blocking: the app
/// calls it from a `Task`, never inside `update`.
pub trait BomBoardsStore: Send + Sync {
    fn write(&self, value: &Value) -> Result<(), String>;
}

/// Writes the kept quantities into `prefs.json`, keeping every other
/// setting (an atomic write under the prefs IO lock).
pub struct PrefsBomBoardsStore {
    path: PathBuf,
}

impl PrefsBomBoardsStore {
    /// The store for the user's real `prefs.json`.
    pub fn user_prefs() -> Self {
        Self {
            path: crate::fonts::prefs_file_path(),
        }
    }
}

impl BomBoardsStore for PrefsBomBoardsStore {
    fn write(&self, value: &Value) -> Result<(), String> {
        crate::fonts::write_prefs_key(&self.path, PREFS_KEY, value.clone())
    }
}

/// The kept quantities by project file, and where they are written.
pub struct BomBoardsState {
    /// The key's entries as read and as changed this session, raw, so an
    /// entry this build cannot read survives a rewrite.
    pub kept: Map<String, Value>,
    pub store: Arc<dyn BomBoardsStore>,
}

impl BomBoardsState {
    /// The state a launch starts with: the kept quantities read from
    /// `prefs` (its whole JSON), written back through `store`.
    pub fn boot(prefs: Option<&Value>, store: Arc<dyn BomBoardsStore>) -> Self {
        let raw = prefs
            .and_then(|prefs| prefs.get(PREFS_KEY))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        // Keys are kept with `/` separators; a key written with `\` (a
        // build before this one on Windows) is read under the same form.
        // Where both spellings are present, the `/` one wins.
        let mut kept = Map::new();
        for (key, value) in &raw {
            if key.contains('\\') {
                kept.entry(neutral_separators(key)).or_insert(value.clone());
            }
        }
        for (key, value) in raw {
            if !key.contains('\\') {
                kept.insert(key, value);
            }
        }
        Self { kept, store }
    }

    /// The boards kept for `project`; 1 when none is kept or the entry is
    /// not a whole number of at least 1.
    pub fn boards_for(&self, project: &Path) -> u32 {
        self.kept
            .get(&project_key(project))
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n >= 1)
            .unwrap_or(1)
    }

    /// Keep `boards` for `project` (1 removes the entry). The key's whole
    /// new value to write, or `None` when nothing changed.
    pub fn keep(&mut self, project: &Path, boards: u32) -> Option<Value> {
        let key = project_key(project);
        let changed = if boards <= 1 {
            self.kept.remove(&key).is_some()
        } else {
            self.kept.insert(key, json!(boards)) != Some(json!(boards))
        };
        changed.then(|| Value::Object(self.kept.clone()))
    }
}

/// The key a project's quantity is kept under: its project file, with `/`
/// separators on every platform, so the same file always has one key.
pub(crate) fn project_key(project: &Path) -> String {
    neutral_separators(&project.display().to_string())
}

fn neutral_separators(path: &str) -> String {
    path.replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nowhere;

    impl BomBoardsStore for Nowhere {
        fn write(&self, _value: &Value) -> Result<(), String> {
            Ok(())
        }
    }

    fn state(prefs: Option<&Value>) -> BomBoardsState {
        BomBoardsState::boot(prefs, Arc::new(Nowhere))
    }

    #[test]
    fn each_project_reads_its_own_quantity_and_one_without_an_entry() {
        let prefs = json!({ "bom_boards": {
            "/w/a/A.snxprj": 4,
            "/w/b/B.snxprj": 0,
            "/w/c/C.snxprj": "ten",
        }});
        let kept = state(Some(&prefs));
        assert_eq!(kept.boards_for(Path::new("/w/a/A.snxprj")), 4);
        assert_eq!(kept.boards_for(Path::new("/w/b/B.snxprj")), 1);
        assert_eq!(kept.boards_for(Path::new("/w/c/C.snxprj")), 1);
        assert_eq!(kept.boards_for(Path::new("/w/d/D.snxprj")), 1);
        assert_eq!(state(None).boards_for(Path::new("/w/a/A.snxprj")), 1);
    }

    #[test]
    fn keeping_writes_the_whole_key_and_leaves_other_entries_alone() {
        let prefs = json!({ "bom_boards": { "/w/c/C.snxprj": "ten" } });
        let mut kept = state(Some(&prefs));
        let a = Path::new("/w/a/A.snxprj");
        let written = kept.keep(a, 4).expect("a change is written");
        assert_eq!(
            written,
            json!({ "/w/a/A.snxprj": 4, "/w/c/C.snxprj": "ten" })
        );
        assert_eq!(kept.keep(a, 4), None, "the same quantity writes nothing");
        // 1 is the default: it is not stored.
        assert_eq!(kept.keep(a, 1), Some(json!({ "/w/c/C.snxprj": "ten" })));
        assert_eq!(kept.keep(a, 1), None);
        assert_eq!(kept.boards_for(a), 1);
    }

    #[test]
    fn a_key_written_with_backslashes_is_found_and_rewritten_with_slashes() {
        // As a Windows build before the fix wrote it: `Path::join` puts a
        // backslash before the file name.
        let prefs = json!({ "bom_boards": { "/w/a\\A.snxprj": 4 } });
        let mut kept = state(Some(&prefs));
        let a = Path::new("/w/a/A.snxprj");
        assert_eq!(kept.boards_for(a), 4);
        assert_eq!(
            kept.keep(a, 6),
            Some(json!({ "/w/a/A.snxprj": 6 })),
            "the entry is kept once, under the slash form"
        );
    }

    #[test]
    fn a_project_path_with_backslashes_keys_with_slashes() {
        assert_eq!(
            project_key(Path::new("C:\\w\\a\\A.snxprj")),
            "C:/w/a/A.snxprj"
        );
        let mut kept = state(None);
        let written = kept.keep(Path::new("/w/a\\A.snxprj"), 3).expect("kept");
        assert_eq!(written, json!({ "/w/a/A.snxprj": 3 }));
        assert_eq!(kept.boards_for(Path::new("/w/a/A.snxprj")), 3);
    }

    #[test]
    fn the_slash_spelling_wins_when_both_are_kept() {
        let prefs = json!({ "bom_boards": {
            "/w/a/A.snxprj": 2,
            "/w/a\\A.snxprj": 9,
        }});
        assert_eq!(
            state(Some(&prefs)).boards_for(Path::new("/w/a/A.snxprj")),
            2
        );
    }
}
