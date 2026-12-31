//! Signex-wide global library preferences.
//!
//! Stage 9 of `v0.9-snxlib-as-file-plan.md`. The Components Panel
//! surfaces three mount sources: Project (auto-mounted from
//! `Project.libraries`), Installed (session-scoped, in-memory), and
//! Global. This module owns the on-disk persistence for the Global
//! source — a single TOML file at
//! `<config_dir>/signex/global_libraries.toml`.
//!
//! Schema (TOML):
//! ```toml
//! [[libraries]]
//! path = "C:\\Users\\caner\\Documents\\Libraries\\Common.snxlib"
//! remote = "git@github.com:caner/common-lib.git"   # optional
//! auto_pull = true                                  # optional
//! ```
//!
//! All fields except `path` are optional. The whole file is optional: a
//! missing file is an empty list. A file that cannot be read or parsed at
//! startup is said in Messages ([`load_reported`]) and the Components Panel
//! renders the Global section empty (no panic). Updates are stricter:
//! adding or removing a library starts from an empty list only when the
//! file is missing, and refuses to write over a file that cannot be read or
//! parsed, so its other entries are not lost (#1352).
//!
//! An entry is one library by its path key ([`fold_key`] under the case
//! rule the caller probed), so two spellings of one path are one entry.
//! Every function that writes takes the prefs file the caller resolved with
//! [`prefs_path`] on the update thread, never on a worker.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use signex_types::lexical_path::resolve_declared;
use signex_types::path_key::{CaseFold, fold_key};

/// One row in `global_libraries.toml`. Mirrors the plan §3 schema —
/// `remote` and `auto_pull` are forward-compat hooks for the
/// upcoming "fetch once a day" Global library refresh; v0.9 uses
/// only `path`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalLibraryEntry {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_pull: Option<bool>,
}

/// Top-level schema — `[[libraries]]` array.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GlobalPrefsFile {
    #[serde(default)]
    libraries: Vec<GlobalLibraryEntry>,
}

/// Resolved on-disk path of `global_libraries.toml`. `None` when the
/// platform can't resolve a config dir (very rare — a stripped-down
/// headless environment). See [`crate::config_root::config_root`].
pub fn prefs_path() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(root) = crate::config_root::isolated::current() {
        return Some(root.join("global_libraries.toml"));
    }
    let root = crate::config_root::config_root()?;
    Some(root.join("global_libraries.toml"))
}

/// Load the global library list from disk: empty when the file is missing
/// (or no config dir resolves), the system's reason when it cannot be read
/// or parsed.
pub fn load() -> Result<Vec<GlobalLibraryEntry>, String> {
    let Some(path) = prefs_path() else {
        return Ok(Vec::new());
    };
    load_at(&path)
}

/// [`load`] at startup: a list that cannot be read or parsed is said in
/// Messages, naming the file, and no global library is loaded. The file is
/// left as it is.
pub fn load_reported(i18n: &signex_i18n::I18n) -> Vec<GlobalLibraryEntry> {
    let Some(path) = prefs_path() else {
        return Vec::new();
    };
    load().unwrap_or_else(|error| {
        let shown = path.display().to_string();
        crate::diagnostics::log_worded_warning(i18n.message_plain(
            signex_i18n::ids::NOTICE_GLOBAL_LIBRARIES_NOT_READ,
            &[
                ("path", shown.as_str().into()),
                ("error", error.as_str().into()),
            ],
        ));
        Vec::new()
    })
}

/// Load from a specific path, as [`load`] does.
pub fn load_at(path: &Path) -> Result<Vec<GlobalLibraryEntry>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str::<GlobalPrefsFile>(&text)
            .map(|f| anchored(f.libraries, path))
            .map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// `entries` as read from the list file at `list`: a relative `path` (a
/// file edited by hand; Signex writes absolute ones) is read against the
/// list file's folder, never the process's working folder, and every path
/// is normalized (`resolve_declared`, #4217). A later save writes the path
/// it resolved to.
fn anchored(entries: Vec<GlobalLibraryEntry>, list: &Path) -> Vec<GlobalLibraryEntry> {
    let folder = list.parent().unwrap_or(Path::new(""));
    (entries.into_iter())
        .map(|entry| GlobalLibraryEntry {
            path: resolve_declared(folder, &entry.path),
            ..entry
        })
        .collect()
}

/// Write the whole list. Private: a caller must hold [`with_list_lock`]
/// across the load that produced `entries` and this write, or another
/// process's concurrent update is lost (#1757).
///
/// Crash-safe: [`signex_types::atomic_io::atomic_write`] writes to a temp
/// sibling, fsyncs it and renames over the destination, so a crash mid-save
/// leaves the previous library list intact rather than a truncated file. It
/// also creates the parent directory, so no separate `create_dir_all` here.
fn save_at(path: &Path, entries: &[GlobalLibraryEntry]) -> Result<(), String> {
    let file = GlobalPrefsFile {
        libraries: entries.to_vec(),
    };
    let text = toml::to_string_pretty(&file)
        .map_err(|e| format!("serialise global_libraries.toml: {e}"))?;
    signex_types::atomic_io::atomic_write(path, text.as_bytes())
        .map_err(|e| format!("write {}: {}", path.display(), e))?;
    Ok(())
}

/// Load for a read-modify-write: like [`load_at`], but a file that exists
/// and cannot be read or parsed is an error rather than an empty list, so a
/// caller about to write never replaces the user's list with a near-empty
/// one (#1352). A missing file is an empty list.
pub fn load_for_update_at(path: &Path) -> Result<Vec<GlobalLibraryEntry>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "{} could not be read ({e}); it was left unchanged",
            path.display()
        )
    })?;
    toml::from_str::<GlobalPrefsFile>(&text)
        .map(|file| anchored(file.libraries, path))
        .map_err(|e| {
            format!(
                "{} could not be parsed ({e}); it was left unchanged. Fix or remove the file, then try again",
                path.display()
            )
        })
}

/// Run `update` while holding an exclusive OS lock on a sidecar file
/// (`<prefs>.lock`) next to the list. The lock spans the caller's
/// load -> modify -> write, so two Signex processes (and two threads) cannot
/// both load the same list and have the last writer drop the other's entry
/// (#1757).
///
/// The lock is on a separate sidecar, not the list: `atomic_write` renames a
/// new file over the list, which would orphan a lock held on the old inode.
/// The sidecar is never replaced or deleted. `File::lock` is advisory
/// `flock` on Unix and `LockFileEx` on Windows; it is released when the
/// handle drops, including if the process crashes.
///
/// One lock for both cases, so there is no separate in-process mutex: every
/// call opens its own `File`, and `flock` (per open file description) and
/// `LockFileEx` (per handle) both make separate handles in the same process
/// exclude each other, exactly as they do across processes.
fn with_list_lock<T>(
    prefs: &Path,
    update: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let mut name = prefs.as_os_str().to_owned();
    name.push(".lock");
    let lock_path = PathBuf::from(name);
    if let Some(parent) = lock_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| format!("open {}: {e}", lock_path.display()))?;
    lock.lock()
        .map_err(|e| format!("lock {}: {e}", lock_path.display()))?;
    update()
}

/// Whether `entry` is the library at `path`: one path key under `fold`, the
/// case rule the caller probed for `path`.
fn is_entry_for(entry: &GlobalLibraryEntry, path: &Path, fold: CaseFold) -> bool {
    entry.path == path || fold_key(&entry.path, fold) == fold_key(path, fold)
}

/// Append a path to the global list and persist. Idempotent — a path
/// already listed (by its path key under `fold`) is skipped. Returns the
/// resulting full list. Resolves the prefs file itself, so it runs on the
/// update thread only; a worker takes [`add_path_at`] with the file the
/// update resolved.
pub fn add_path(path: PathBuf, fold: CaseFold) -> Result<Vec<GlobalLibraryEntry>, String> {
    let prefs = prefs_path().ok_or_else(|| "no user config dir available".to_string())?;
    add_path_at(&prefs, path, fold)
}

/// [`add_path`] against an explicit prefs file.
pub fn add_path_at(
    prefs: &Path,
    path: PathBuf,
    fold: CaseFold,
) -> Result<Vec<GlobalLibraryEntry>, String> {
    with_list_lock(prefs, || {
        let mut current = load_for_update_at(prefs)?;
        if !current.iter().any(|e| is_entry_for(e, &path, fold)) {
            current.push(GlobalLibraryEntry {
                path,
                remote: None,
                auto_pull: None,
            });
            save_at(prefs, &current)?;
        }
        Ok(current)
    })
}

/// Add `path` to an in-memory list unless it is already there (same
/// path-key identity as [`add_path_at`]). For a handler whose list may
/// have changed since a worker persisted the entry.
pub fn merge_path(list: &mut Vec<GlobalLibraryEntry>, path: PathBuf, fold: CaseFold) {
    if !list.iter().any(|e| is_entry_for(e, &path, fold)) {
        list.push(GlobalLibraryEntry {
            path,
            remote: None,
            auto_pull: None,
        });
    }
}

/// Remove a path (every entry with its path key under `fold`) from the
/// global list in the prefs file `prefs` and persist; the resulting full
/// list. The caller resolves `prefs` (with [`prefs_path`]) where it reads
/// the list, never on the worker, so the write lands in the file it read (a
/// test's isolated config root included).
pub fn remove_path_at(
    prefs: &Path,
    path: &Path,
    fold: CaseFold,
) -> Result<Vec<GlobalLibraryEntry>, String> {
    with_list_lock(prefs, || {
        let mut current = load_for_update_at(prefs)?;
        let before = current.len();
        current.retain(|e| !is_entry_for(e, path, fold));
        if current.len() != before {
            save_at(prefs, &current)?;
        }
        Ok(current)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #3246: the Start screen design names the removal the app runs,
    /// `remove_path_at` against the prefs file the update resolved. The
    /// helper that resolved it on the worker is gone; a call to it from a
    /// test would bring back the shared-root race.
    #[test]
    fn the_start_screen_design_names_the_removal_the_app_runs() {
        const DOC: &str =
            include_str!("../../../../../docs/architecture/start-screen-libraries.md");
        assert!(DOC.contains("`global_prefs::remove_path_at`"));
        assert!(!DOC.contains("global_prefs::remove_path`"));
    }

    /// #1352: an unparseable file must not be replaced by a near-empty list
    /// when the user adds or removes a library.
    #[test]
    fn add_and_remove_leave_an_unparseable_file_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("global_libraries.toml");
        let corrupt = "libraries = [ { path = \"/a.snxlib\" }, oops";
        std::fs::write(&prefs, corrupt).unwrap();

        let err = add_path_at(&prefs, PathBuf::from("/b.snxlib"), CaseFold::PRESERVE).unwrap_err();
        assert!(err.contains("left unchanged"), "{err}");
        assert_eq!(std::fs::read_to_string(&prefs).unwrap(), corrupt);

        let err = remove_path_at(&prefs, Path::new("/a.snxlib"), CaseFold::PRESERVE).unwrap_err();
        assert!(err.contains("left unchanged"), "{err}");
        assert_eq!(std::fs::read_to_string(&prefs).unwrap(), corrupt);
    }

    /// Concurrent adds must all land: each used to load the same list and the
    /// last writer dropped the others' entries.
    #[test]
    fn concurrent_adds_all_land() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("global_libraries.toml");
        let root = tmp.path();
        std::thread::scope(|scope| {
            for n in 0..16 {
                let prefs = &prefs;
                scope.spawn(move || {
                    add_path_at(
                        prefs,
                        root.join(format!("lib{n}.snxlib")),
                        CaseFold::PRESERVE,
                    )
                    .unwrap();
                });
            }
        });
        assert_eq!(load_at(&prefs).unwrap().len(), 16);
    }

    #[test]
    fn merge_path_keeps_existing_entries_and_skips_duplicates() {
        let mut list = vec![GlobalLibraryEntry {
            path: PathBuf::from("/a.snxlib"),
            remote: Some("r".into()),
            auto_pull: None,
        }];
        merge_path(&mut list, PathBuf::from("/a.snxlib"), CaseFold::PRESERVE);
        merge_path(&mut list, PathBuf::from("/b.snxlib"), CaseFold::PRESERVE);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].remote.as_deref(), Some("r"));
        assert_eq!(list[1].path, PathBuf::from("/b.snxlib"));
    }

    /// #1757: concurrent adds, each with its own lock handle, must all land.
    /// Threads exercise the same OS lock a second process would use.
    #[test]
    fn concurrent_adds_and_removes_never_lose_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("global_libraries.toml");
        let workers: Vec<_> = (0..4)
            .map(|w| {
                let prefs = prefs.clone();
                let root = tmp.path().to_path_buf();
                std::thread::spawn(move || {
                    for i in 0..25 {
                        let keep = root.join(format!("w{w}/keep{i}.snxlib"));
                        let temp = root.join(format!("w{w}/temp{i}.snxlib"));
                        add_path_at(&prefs, temp.clone(), CaseFold::PRESERVE).unwrap();
                        add_path_at(&prefs, keep, CaseFold::PRESERVE).unwrap();
                        remove_path_at(&prefs, &temp, CaseFold::PRESERVE).unwrap();
                    }
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        let list = load_at(&prefs).unwrap();
        assert_eq!(list.len(), 100, "entries lost: {}", 100 - list.len());
        assert!(
            list.iter()
                .all(|e| e.path.to_string_lossy().contains("keep"))
        );
    }

    /// #1757: the guarantee is an OS lock on the sidecar, not an in-process
    /// mutex. A separate handle holding the sidecar (as another process
    /// would) must block `add_path_at` until it is released.
    #[test]
    fn add_waits_for_a_foreign_holder_of_the_sidecar_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("global_libraries.toml");
        let foreign = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(tmp.path().join("global_libraries.toml.lock"))
            .unwrap();
        foreign.lock().unwrap();

        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = {
            let prefs = prefs.clone();
            std::thread::spawn(move || {
                let result = add_path_at(&prefs, PathBuf::from("/b.snxlib"), CaseFold::PRESERVE);
                done_tx.send(()).unwrap();
                result
            })
        };
        assert!(
            done_rx
                .recv_timeout(std::time::Duration::from_millis(200))
                .is_err(),
            "add_path_at finished while another handle held the list lock"
        );

        foreign.unlock().unwrap();
        done_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("add_path_at did not resume after the lock was released");
        worker.join().unwrap().unwrap();
        assert_eq!(load_at(&prefs).unwrap().len(), 1);
    }

    #[test]
    fn add_to_a_missing_file_creates_it() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("global_libraries.toml");
        let file = tmp.path().join("b.snxlib");
        let list = add_path_at(&prefs, file, CaseFold::PRESERVE).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(load_at(&prefs), Ok(list));
    }

    #[test]
    fn load_returns_empty_when_file_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("does-not-exist.toml");
        assert_eq!(load_at(&path), Ok(Vec::new()));
    }

    /// app-panels-2-10: a file that cannot be parsed is an error, not an
    /// empty list, so startup can say so.
    #[test]
    fn load_says_why_a_broken_file_gave_no_list() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("global_libraries.toml");
        std::fs::write(&path, "libraries = [ oops").unwrap();
        assert!(load_at(&path).is_err());
    }

    /// app-panels-2-12: two spellings of one path under a case-folding
    /// rule are one entry when added, merged and removed; a case-keeping
    /// rule keeps them apart.
    #[test]
    fn two_spellings_of_one_path_are_one_entry_under_a_folding_rule() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("global_libraries.toml");
        let (one, other) = (
            tmp.path().join("x").join("Lib.snxlib"),
            tmp.path().join("x").join("LIB.snxlib"),
        );
        let fold = CaseFold::case_only();
        add_path_at(&prefs, one.clone(), fold).unwrap();
        let list = add_path_at(&prefs, other.clone(), fold).unwrap();
        assert_eq!(list.len(), 1);
        let mut merged = list.clone();
        merge_path(&mut merged, other.clone(), fold);
        assert_eq!(merged, list);
        merge_path(&mut merged, other.clone(), CaseFold::PRESERVE);
        assert_eq!(merged.len(), 2, "a case-keeping volume keeps both");
        assert!(remove_path_at(&prefs, &other, fold).unwrap().is_empty());
    }

    #[test]
    fn round_trip_serialises_path_only_entry() {
        let entries = vec![GlobalLibraryEntry {
            path: PathBuf::from("/tmp/foo.snxlib"),
            remote: None,
            auto_pull: None,
        }];
        let file = GlobalPrefsFile {
            libraries: entries.clone(),
        };
        let text = toml::to_string_pretty(&file).unwrap();
        let back: GlobalPrefsFile = toml::from_str(&text).unwrap();
        assert_eq!(back.libraries, entries);
    }

    #[test]
    fn round_trip_preserves_remote_and_auto_pull() {
        let entries = vec![GlobalLibraryEntry {
            path: PathBuf::from("/tmp/bar.snxlib"),
            remote: Some("git@github.com:caner/bar.git".to_string()),
            auto_pull: Some(true),
        }];
        let file = GlobalPrefsFile {
            libraries: entries.clone(),
        };
        let text = toml::to_string_pretty(&file).unwrap();
        let back: GlobalPrefsFile = toml::from_str(&text).unwrap();
        assert_eq!(back.libraries, entries);
    }

    /// `save_at` must go through `atomic_write`, not `fs::write`: a failed
    /// save leaves the previously persisted list fully intact.
    ///
    /// Discriminator: denying new-file creation in the destination's
    /// parent directory makes `atomic_write`'s temp-file creation fail
    /// before it can touch the destination, regardless of the unique
    /// per-writer temp name it picks (#416). A plain `fs::write` would
    /// ignore that and clobber the old file — so this test fails on a
    /// revert.
    #[test]
    fn save_at_leaves_original_intact_when_write_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("global_libraries.toml");
        let original = vec![GlobalLibraryEntry {
            path: PathBuf::from("/tmp/keep-me.snxlib"),
            remote: None,
            auto_pull: None,
        }];
        save_at(&path, &original).unwrap();
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(!crate::test_support::has_stray_tmp(path.parent().unwrap()));

        let _deny = crate::test_support::DenyNewFiles::on(path.parent().unwrap());
        let replacement = vec![GlobalLibraryEntry {
            path: PathBuf::from("/tmp/clobber.snxlib"),
            remote: None,
            auto_pull: None,
        }];
        assert!(save_at(&path, &replacement).is_err());

        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }

    /// #4217: a relative entry in the list file (edited by hand) is read
    /// against the list file's folder, by the startup load and by a
    /// read-modify-write alike, never the working folder; an absolute one
    /// stands alone. The list sits in a temporary folder, not the test's
    /// working folder.
    #[test]
    fn a_relative_entry_is_read_against_the_list_files_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let prefs = tmp.path().join("global_libraries.toml");
        let absolute = tmp.path().join("elsewhere").join("A.snxlib");
        let file = GlobalPrefsFile {
            libraries: [
                PathBuf::from("libs/Common.snxlib"),
                absolute.clone(),
                PathBuf::from("libs/../shared/B.snxlib"),
            ]
            .into_iter()
            .map(|path| GlobalLibraryEntry {
                path,
                remote: None,
                auto_pull: None,
            })
            .collect(),
        };
        std::fs::write(&prefs, toml::to_string_pretty(&file).unwrap()).unwrap();
        let wanted = vec![
            tmp.path().join("libs").join("Common.snxlib"),
            absolute,
            tmp.path().join("shared").join("B.snxlib"),
        ];
        let paths = |list: Vec<GlobalLibraryEntry>| -> Vec<PathBuf> {
            list.into_iter().map(|entry| entry.path).collect()
        };
        assert_eq!(paths(load_at(&prefs).unwrap()), wanted);
        assert_eq!(paths(load_for_update_at(&prefs).unwrap()), wanted);
        // A removal names the library by the path it resolved to.
        let left = remove_path_at(&prefs, &wanted[0], CaseFold::PRESERVE).unwrap();
        assert_eq!(paths(left), wanted[1..].to_vec());
        // The save writes each entry left as the full path it resolved to,
        // `..` gone (Caner, 2026-12-30).
        let text = std::fs::read_to_string(&prefs).unwrap();
        let saved = toml::from_str::<GlobalPrefsFile>(&text).unwrap().libraries;
        let saved: Vec<String> = (saved.into_iter())
            .map(|entry| entry.path.to_string_lossy().into_owned())
            .collect();
        let spelled: Vec<String> = (wanted[1..].iter())
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        assert_eq!(saved, spelled, "{text}");
    }

    #[test]
    fn malformed_toml_returns_empty_via_load_path_logic() {
        // Mirror the path the loader takes when toml::from_str fails.
        let bad = "not a valid [[libraries]] toml";
        let result = toml::from_str::<GlobalPrefsFile>(bad);
        assert!(result.is_err());
    }
}
