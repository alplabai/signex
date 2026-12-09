//! The Build quantities a build before #3715 kept in the user's
//! `prefs.json` (#3463), read once to move them into the project. The
//! project file keeps the quantity now (`bom_build_quantity`, DECISIONS
//! 2026-12-09); nothing writes this key any more except to drop a project's
//! entry after the move was saved. The key held one whole number per
//! project file; an entry this build cannot read is never moved, stays as
//! it is and reads as 1.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value};

use crate::app::ProjectId;

/// The `prefs.json` key.
pub const PREFS_KEY: &str = "bom_boards";

/// Where the key is rewritten when a moved entry is dropped. The production
/// store is [`PrefsBomBoardsStore`]; tests substitute a recorder. Blocking:
/// the app calls it from a `Task`, never inside `update`.
pub trait BomBoardsStore: Send + Sync {
    fn write(&self, value: &Value) -> Result<(), String>;
}

/// Writes the key into `prefs.json`, keeping every other setting (an atomic
/// write under the prefs IO lock).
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

/// The quantities `prefs.json` still keeps, by project file.
pub struct BomBoardsState {
    /// The key's entries as read, raw, so an entry this build cannot read
    /// survives a rewrite.
    pub kept: Map<String, Value>,
    pub store: Arc<dyn BomBoardsStore>,
    /// The projects whose entry was moved into the project this session:
    /// cut down to its leftover after the project's next save.
    pub moved: HashMap<ProjectId, MovedEntry>,
    /// The cut being written and the saves waiting for it.
    pub cuts: CutQueue,
}

/// The cuts of one preferences key (#3715), written one at a time, so each
/// write is `kept` (what landed) with its own cut and no other.
#[derive(Debug, Default)]
pub struct CutQueue {
    /// The cut being written: `kept` takes it only once its write landed.
    pub writing: Option<CutInFlight>,
    /// The latest saved bytes of each project saved while a cut was being
    /// written, checked again once it lands.
    pub saved_again: HashMap<ProjectId, Vec<u8>>,
}

/// A cut of one project's entry whose write has not answered yet.
#[derive(Debug, Clone, PartialEq)]
pub struct CutInFlight {
    pub project: ProjectId,
    /// The entry's key.
    pub key: String,
    /// What the entry is cut down to; `None` drops it.
    pub leftover: Option<Value>,
}

/// A project's preferences entry moved into the project this session
/// (#3715), waiting for the project's next save.
#[derive(Debug, Clone, PartialEq)]
pub struct MovedEntry {
    /// The entry's key.
    pub key: String,
    /// What stays in `prefs.json` after the save: what the project could
    /// not take (a refused key, a value out of range or unreadable). `None`
    /// drops the entry.
    pub leftover: Option<Value>,
    /// The values not copied because the project held its own: the saved
    /// file must still hold each, or it goes back into the entry.
    pub held: Vec<HeldValue>,
    /// The entry was the bare number, not `{"project": .., "lines": ..}`.
    pub is_bare: bool,
    /// The General history step that copied the values; `None` when there
    /// was nothing to copy.
    pub step: Option<signex_engine::GeneralStepRef>,
}

/// A value of an entry the move left alone because the project held one of
/// its own (#3715), as the entry wrote it.
#[derive(Debug, Clone, PartialEq)]
pub enum HeldValue {
    /// The project's overage or Build quantity.
    Own(Value),
    /// A line's overage: the line as the entry names it, its stored key and
    /// the value.
    Line {
        line: String,
        key: String,
        value: Value,
    },
}

/// Set `kept[key]` to `leftover`, or drop it with `None`. The key's whole
/// new value to write, or `None` when nothing changed.
pub(crate) fn keep_only(
    kept: &mut Map<String, Value>,
    key: &str,
    leftover: Option<Value>,
) -> Option<Value> {
    if kept.get(key) == leftover.as_ref() {
        return None;
    }
    match leftover {
        Some(value) => kept.insert(key.to_string(), value),
        None => kept.remove(key),
    };
    Some(Value::Object(kept.clone()))
}

impl BomBoardsState {
    /// The state a launch starts with: the kept quantities read from
    /// `prefs` (its whole JSON), rewritten through `store`.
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
        Self {
            kept,
            store,
            moved: HashMap::new(),
            cuts: CutQueue::default(),
        }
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

    /// Drop the entry under `key`. The key's whole new value to write, or
    /// `None` when there was none; every other entry stays as read.
    pub fn forget(&mut self, key: &str) -> Option<Value> {
        self.keep_only(key, None)
    }

    /// Cut the entry under `key` down to `leftover` ([`keep_only`]).
    pub fn keep_only(&mut self, key: &str, leftover: Option<Value>) -> Option<Value> {
        keep_only(&mut self.kept, key, leftover)
    }
}

/// The key a project's entry is kept under: its project file, with `/`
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
    use serde_json::json;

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
    fn forgetting_writes_the_whole_key_and_leaves_other_entries_alone() {
        let prefs = json!({ "bom_boards": { "/w/a/A.snxprj": 4, "/w/c/C.snxprj": "ten" } });
        let mut kept = state(Some(&prefs));
        let a = Path::new("/w/a/A.snxprj");
        assert_eq!(
            kept.forget(&project_key(a)),
            Some(json!({ "/w/c/C.snxprj": "ten" }))
        );
        assert_eq!(kept.forget(&project_key(a)), None, "nothing left to drop");
        assert_eq!(kept.boards_for(a), 1);
    }

    #[test]
    fn a_key_written_with_backslashes_is_found_and_forgotten() {
        // As a Windows build before the fix wrote it: `Path::join` puts a
        // backslash before the file name.
        let prefs = json!({ "bom_boards": { "/w/a\\A.snxprj": 4 } });
        let mut kept = state(Some(&prefs));
        let a = Path::new("/w/a/A.snxprj");
        assert_eq!(kept.boards_for(a), 4);
        assert_eq!(
            kept.forget(&project_key(a)),
            Some(json!({})),
            "the entry is found under the slash form"
        );
    }

    #[test]
    fn a_project_path_with_backslashes_keys_with_slashes() {
        assert_eq!(
            project_key(Path::new("C:\\w\\a\\A.snxprj")),
            "C:/w/a/A.snxprj"
        );
        let prefs = json!({ "bom_boards": { "/w/a/A.snxprj": 3 } });
        let mut kept = state(Some(&prefs));
        assert_eq!(kept.boards_for(Path::new("/w/a\\A.snxprj")), 3);
        assert_eq!(
            kept.forget(&project_key(Path::new("/w/a\\A.snxprj"))),
            Some(json!({}))
        );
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
