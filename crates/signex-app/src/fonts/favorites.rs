//! The Favorites panel's starred components in `prefs.json` (#3504, mockup
//! row 224; Caner, 2026-12-03: per user, kept with the preferences, no
//! project format change). One key holding a list in the order the
//! components were starred. Each entry names the library row the
//! Components panel places by (library file, table, row id) and the part
//! number and library name it had when starred, so a favorite whose library
//! is no longer loaded can still be named.
//!
//! ```json
//! "favorite_components": [
//!   { "library": "/libs/passives.snxlib", "table": "resistors",
//!     "row_id": "0192…", "part": "RC0402FR-0710KL", "library_name": "Passives" }
//! ]
//! ```
//!
//! A missing key or a value of the wrong shape reads as no favorites and is
//! left as it is until the user stars a component. An entry this build
//! cannot read is skipped on read and kept on write.

use crate::library::state::ComponentsPanelRowKey;

use super::*;

/// The `prefs.json` key.
pub const FAVORITES_KEY: &str = "favorite_components";

/// One starred component: the row it names and how it was named when
/// starred.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavoriteComponent {
    pub key: ComponentsPanelRowKey,
    /// The part number when starred.
    pub part: String,
    /// The library's display name when starred.
    pub library: String,
}

/// The starred components, in the order they were starred.
pub fn read_favorites_from(json: Option<&serde_json::Value>) -> Vec<FavoriteComponent> {
    json.and_then(|j| j.get(FAVORITES_KEY))
        .and_then(serde_json::Value::as_array)
        .map(|entries| entries.iter().filter_map(favorite_of).collect())
        .unwrap_or_default()
}

/// The entry as a favorite; `None` for an entry this build cannot read.
fn favorite_of(entry: &serde_json::Value) -> Option<FavoriteComponent> {
    let field = |name: &str| entry.get(name).and_then(serde_json::Value::as_str);
    let library_path = field("library").filter(|p| !p.is_empty())?;
    let table = field("table").filter(|t| !t.is_empty())?;
    let row_id = uuid::Uuid::parse_str(field("row_id")?).ok()?;
    Some(FavoriteComponent {
        key: ComponentsPanelRowKey {
            library_path: PathBuf::from(library_path),
            table: table.to_owned(),
            row_id: signex_library::RowId::from_uuid(row_id),
        },
        part: field("part").unwrap_or_default().to_owned(),
        library: field("library_name").unwrap_or_default().to_owned(),
    })
}

fn entry_of(favorite: &FavoriteComponent) -> serde_json::Value {
    serde_json::json!({
        "library": favorite.key.library_path.display().to_string(),
        "table": favorite.key.table,
        "row_id": favorite.key.row_id.as_uuid().to_string(),
        "part": favorite.part,
        "library_name": favorite.library,
    })
}

/// Save `favorites` into `path`, replacing the list and keeping the other
/// keys. Entries of the old list this build cannot read stay, after it.
pub fn write_favorites_at(path: &Path, favorites: &[FavoriteComponent]) {
    update_prefs_json(path, FAVORITES_KEY, |prefs| {
        let mut entries: Vec<serde_json::Value> = favorites.iter().map(entry_of).collect();
        if let Some(old) = prefs.get(FAVORITES_KEY).and_then(|v| v.as_array()) {
            entries.extend(old.iter().filter(|e| favorite_of(e).is_none()).cloned());
        }
        prefs.insert(FAVORITES_KEY.to_string(), serde_json::Value::Array(entries));
    })
}

/// The task that saves `favorites` to `store` off the UI thread. Writes of
/// the key land in the order they were started.
pub fn save_favorites(
    store: FavoritesStore,
    favorites: Vec<FavoriteComponent>,
) -> iced::Task<crate::app::Message> {
    background_pref_write(FAVORITES_KEY, move || store.write(&favorites))
}

/// Where an app saves its favorites: the user's `prefs.json`, or in a test
/// a file of that app's own, so a test's save never reaches the prefs file
/// every test of the process shares (the board corner store's rule, #3495).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavoritesStore {
    path: PathBuf,
}

impl FavoritesStore {
    /// The store for an explicit prefs file.
    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// The store an app boots with: the user's `prefs.json`; under the test
    /// redirect a fresh file per app.
    pub fn for_boot() -> Self {
        if crate::config_root::is_test_redirect_active() {
            Self::isolated_favorites_for_test()
        } else {
            Self::at(prefs_path())
        }
    }

    /// A prefs file no other app of the process writes or reads: a new
    /// folder per call, under the system temp folder (created by the first
    /// write).
    fn isolated_favorites_for_test() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "signex-test-favorites-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        Self::at(dir.join("prefs.json"))
    }

    /// The prefs file this store writes.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Save `favorites` here without clobbering other keys.
    pub fn write(&self, favorites: &[FavoriteComponent]) {
        write_favorites_at(&self.path, favorites)
    }
}

impl Default for FavoritesStore {
    fn default() -> Self {
        Self::for_boot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn favorite(n: u128, part: &str) -> FavoriteComponent {
        FavoriteComponent {
            key: ComponentsPanelRowKey {
                library_path: PathBuf::from("/libs/passives.snxlib"),
                table: "resistors".into(),
                row_id: signex_library::RowId::from_uuid(uuid::Uuid::from_u128(n)),
            },
            part: part.into(),
            library: "Passives".into(),
        }
    }

    /// The list survives a save and a read in its order, and other keys
    /// stay.
    #[test]
    fn favorites_round_trip_in_order_and_keep_other_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r#"{"theme":"graphite_dark"}"#).expect("seed");
        let list = vec![favorite(2, "R2"), favorite(1, "R1")];
        write_favorites_at(&path, &list);
        let json = read_prefs_json(&path).expect("prefs");
        assert_eq!(json["theme"], "graphite_dark");
        assert_eq!(read_favorites_from(Some(&json)), list);
    }

    /// A missing key, a value of the wrong shape or an entry this build
    /// cannot read gives no favorite for it, never an error.
    #[test]
    fn a_missing_or_unreadable_key_reads_as_no_favorites() {
        assert!(read_favorites_from(None).is_empty());
        for raw in [
            r#"{}"#,
            r#"{"favorite_components": 3}"#,
            r#"{"favorite_components": {"a": 1}}"#,
            r#"{"favorite_components": [7, {"library": "/l.snxlib", "table": "t"}]}"#,
            r#"{"favorite_components": [{"library": "", "table": "t", "row_id": "00000000-0000-0000-0000-000000000001"}]}"#,
        ] {
            let json: serde_json::Value = serde_json::from_str(raw).expect("json");
            assert!(read_favorites_from(Some(&json)).is_empty(), "{raw}");
        }
    }

    /// An entry a newer build wrote that this one cannot read is kept by a
    /// write, after the list.
    #[test]
    fn a_write_keeps_the_entries_this_build_cannot_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("prefs.json");
        let unknown = serde_json::json!({ "snippet": "/s/led.snxsch" });
        let seed = serde_json::json!({ FAVORITES_KEY: [entry_of(&favorite(1, "R1")), unknown] });
        std::fs::write(&path, seed.to_string()).expect("seed");
        write_favorites_at(&path, &[favorite(3, "R3")]);
        let json = read_prefs_json(&path).expect("prefs");
        assert_eq!(read_favorites_from(Some(&json)), vec![favorite(3, "R3")]);
        assert_eq!(json[FAVORITES_KEY][1], unknown);
    }

    /// A test app's store is its own file, never the prefs file the test
    /// process shares.
    #[test]
    fn a_test_store_is_not_the_shared_prefs_file() {
        let (a, b) = (FavoritesStore::for_boot(), FavoritesStore::for_boot());
        assert_ne!(a.path(), prefs_path().as_path());
        assert_ne!(a.path(), b.path());
    }
}
