//! File ▸ Open Recent — the ordered, capped, de-duplicated list of
//! projects the user opened last.
//!
//! Pure list logic only. Persistence lives next to the other preference
//! readers/writers (`crate::fonts::read_recent_projects` /
//! `write_recent_projects_and_times`), and the menu reads
//! [`RecentProjects::entries`]. Each entry also carries when it was last
//! opened, which the Start screen shows; an entry saved before the times
//! were kept has none.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many projects File ▸ Open Recent remembers.
pub const MAX_RECENT_PROJECTS: usize = 10;

/// Most-recent-first list of absolute project paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecentProjects {
    entries: Vec<PathBuf>,
    /// When each entry was last opened, in Unix seconds, keyed by the
    /// entry's spelling. Holds listed entries only.
    opened: BTreeMap<PathBuf, i64>,
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many paths this thread canonicalised for the lists.
    pub(crate) static CANONICALISED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Canonical spelling of `path`, used both to store and to compare.
///
/// A path that cannot be canonicalised (the project vanished, or the
/// volume is offline) keeps its given spelling so it can still be listed
/// and later dropped by [`RecentProjects::remove`].
fn canonical(path: &Path) -> PathBuf {
    #[cfg(test)]
    CANONICALISED.with(|count| count.set(count.get() + 1));
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    strip_verbatim_prefix(resolved)
}

/// `std::fs::canonicalize` returns `\\?\C:\…` on Windows; strip the
/// verbatim prefix so the label and the native dialogs show the path the
/// user knows. A `\\?\UNC\` path keeps its spelling.
pub(crate) fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

impl RecentProjects {
    /// Build a list from persisted paths, applying the same canonical
    /// de-duplication and cap as [`Self::record`] so a hand-edited
    /// `prefs.json` cannot exceed either.
    pub fn from_paths(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut entries: Vec<PathBuf> = Vec::new();
        for path in paths {
            let path = canonical(&path);
            if !entries.contains(&path) {
                entries.push(path);
            }
        }
        entries.truncate(MAX_RECENT_PROJECTS);
        Self {
            entries,
            opened: BTreeMap::new(),
        }
    }

    /// Give the listed entries the persisted last-opened times (Unix
    /// seconds), keyed by path as `prefs.json` spells them. A key that is
    /// not listed is dropped; an entry without one keeps no time.
    pub fn restore_opened(&mut self, opened: impl IntoIterator<Item = (PathBuf, i64)>) {
        for (path, at) in opened {
            let path = canonical(&path);
            if self.entries.contains(&path) {
                self.opened.insert(path, at);
            }
        }
    }

    /// Paths, most recent first.
    pub fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    /// When `path` (as spelled in the list) was last opened, in Unix
    /// seconds; `None` when it is not listed or the time is not known.
    pub fn opened_at(&self, path: &Path) -> Option<i64> {
        self.opened.get(path).copied()
    }

    /// Every known last-opened time, for persisting beside the list.
    pub fn opened_times(&self) -> &BTreeMap<PathBuf, i64> {
        &self.opened
    }

    /// Remember `path` as the most recent project, opened now. A path
    /// already listed (under any spelling that canonicalises the same)
    /// moves to the front instead of appearing twice; the oldest entry
    /// falls off past the cap.
    pub fn record(&mut self, path: &Path) {
        self.record_at(path, chrono::Utc::now().timestamp());
    }

    /// [`Self::record`] with the time it was opened, in Unix seconds.
    pub fn record_at(&mut self, path: &Path, opened_at: i64) {
        let path = canonical(path);
        self.list_first(path, opened_at);
        self.entries.truncate(MAX_RECENT_PROJECTS);
        self.forget_unlisted_times();
    }

    /// [`Self::record`] without reading the disk, for the update thread:
    /// `path` is listed as given, opened at `opened_at` (Unix seconds, read
    /// by the caller from the app's clock), until [`Self::respell`] puts
    /// the list's spelling in its place. The cap waits for `respell` too,
    /// so an entry listed under another spelling of `path` does not push
    /// the last one off.
    pub fn record_as_given(&mut self, path: &Path, opened_at: i64) {
        self.list_first(path.to_path_buf(), opened_at);
    }

    /// The entry `given` (listed by [`Self::record_as_given`]) takes the
    /// list's spelling of it, `spelled` ([`Self::spelling_of`], read off the
    /// update thread), in place and with its time; another entry with that
    /// spelling is dropped and the cap applies. Returns whether `given` was
    /// still listed.
    pub fn respell(&mut self, given: &Path, spelled: PathBuf) -> bool {
        let Some(at) = self.entries.iter().position(|entry| entry == given) else {
            return false;
        };
        self.entries.remove(at);
        let shift = self.entries[..at]
            .iter()
            .filter(|entry| **entry == spelled)
            .count();
        self.entries.retain(|entry| *entry != spelled);
        self.entries.insert(at - shift, spelled.clone());
        if let Some(time) = self.opened.remove(given) {
            self.opened.insert(spelled, time);
        }
        self.entries.truncate(MAX_RECENT_PROJECTS);
        self.forget_unlisted_times();
        true
    }

    /// `path`, as spelled, goes first, opened at `opened_at`.
    fn list_first(&mut self, path: PathBuf, opened_at: i64) {
        self.entries.retain(|entry| *entry != path);
        self.entries.insert(0, path.clone());
        self.opened.insert(path, opened_at);
    }

    /// Drop `path` (as spelled in the list). Returns whether it was there.
    pub fn remove(&mut self, path: &Path) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry != path);
        self.opened.remove(path);
        self.entries.len() != before
    }

    fn forget_unlisted_times(&mut self) {
        let entries = &self.entries;
        self.opened.retain(|path, _| entries.contains(path));
    }

    /// How the list spells `path` today. Read it before the file moves:
    /// afterwards the path no longer exists to canonicalise, and
    /// [`Self::replace`] must be given the spelling the list stored.
    pub fn spelling_of(path: &Path) -> PathBuf {
        canonical(path)
    }

    /// Point the entry `old` (as spelled in the list) at `new`, keeping its
    /// place, after a project was renamed or moved. A list that did not
    /// hold `old` is left alone. If `new` is already listed, the entry at
    /// `old` is dropped instead of leaving a duplicate. Returns whether the
    /// list changed.
    pub fn replace(&mut self, old: &Path, new: &Path) -> bool {
        if !self.entries.iter().any(|entry| entry == old) {
            return false;
        }
        let new = canonical(new);
        self.replace_spelled(old, new)
    }

    /// [`Self::replace`] with `new` already spelled as the list spells it
    /// ([`Self::spelling_of`]), so a caller that needs the spelling too
    /// reads the disk once.
    pub fn replace_spelled(&mut self, old: &Path, new: PathBuf) -> bool {
        let Some(at) = self.entries.iter().position(|entry| entry == old) else {
            return false;
        };
        if self.entries[at] == new {
            return false;
        }
        let time = self.opened.remove(old);
        if self.entries.contains(&new) {
            self.entries.remove(at);
        } else {
            if let Some(time) = time {
                self.opened.insert(new.clone(), time);
            }
            self.entries[at] = new;
        }
        true
    }

    /// Forget every entry.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.opened.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_in(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, b"").expect("create project file");
        path
    }

    #[test]
    fn the_verbatim_drive_prefix_is_dropped_and_a_share_keeps_its_spelling() {
        let stripped = |path: &str| strip_verbatim_prefix(PathBuf::from(path));
        assert_eq!(
            stripped(r"\\?\C:\w\a.snxprj"),
            PathBuf::from(r"C:\w\a.snxprj")
        );
        for kept in [r"\\?\UNC\srv\w\a.snxprj", r"C:\w\a.snxprj", "/w/a.snxprj"] {
            assert_eq!(stripped(kept), PathBuf::from(kept));
        }
    }

    #[test]
    fn record_puts_the_newest_first() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let b = project_in(dir.path(), "b.snxprj");
        let mut recent = RecentProjects::default();
        recent.record(&a);
        recent.record(&b);
        assert_eq!(recent.entries(), [canonical(&b), canonical(&a)]);
    }

    #[test]
    fn record_caps_the_list_and_drops_the_oldest() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut recent = RecentProjects::default();
        let mut first = None;
        for i in 0..MAX_RECENT_PROJECTS + 3 {
            let path = project_in(dir.path(), &format!("p{i}.snxprj"));
            first.get_or_insert_with(|| canonical(&path));
            recent.record(&path);
        }
        assert_eq!(recent.entries().len(), MAX_RECENT_PROJECTS);
        assert!(!recent.entries().contains(&first.expect("first path")));
    }

    #[test]
    fn the_same_project_under_two_spellings_is_listed_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).expect("mkdir");
        let path = project_in(dir.path(), "a.snxprj");
        let roundabout = sub.join("..").join("a.snxprj");
        let mut recent = RecentProjects::default();
        recent.record(&path);
        recent.record(&roundabout);
        assert_eq!(recent.entries().len(), 1);
    }

    #[test]
    fn re_recording_moves_an_entry_to_the_front() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let b = project_in(dir.path(), "b.snxprj");
        let mut recent = RecentProjects::default();
        recent.record(&a);
        recent.record(&b);
        recent.record(&a);
        assert_eq!(recent.entries(), [canonical(&a), canonical(&b)]);
    }

    #[test]
    fn from_paths_dedupes_and_caps_a_hand_edited_list() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let many = std::iter::repeat_n(a, 3).chain(
            (0..MAX_RECENT_PROJECTS + 5).map(|i| dir.path().join(format!("gone{i}.snxprj"))),
        );
        let recent = RecentProjects::from_paths(many);
        assert_eq!(recent.entries().len(), MAX_RECENT_PROJECTS);
        assert_eq!(
            recent
                .entries()
                .iter()
                .filter(|p| p.ends_with("a.snxprj"))
                .count(),
            1
        );
    }

    #[test]
    fn replace_keeps_the_place_of_a_renamed_project() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let b = project_in(dir.path(), "b.snxprj");
        let mut recent = RecentProjects::default();
        recent.record(&a);
        recent.record(&b);
        let key = RecentProjects::spelling_of(&a);
        let renamed = dir.path().join("c.snxprj");
        std::fs::rename(&a, &renamed).expect("rename");
        assert!(recent.replace(&key, &renamed));
        assert_eq!(recent.entries(), [canonical(&b), canonical(&renamed)]);
        assert!(!recent.replace(&key, &renamed), "the old entry is gone");
    }

    #[test]
    fn replace_onto_an_already_listed_path_leaves_no_duplicate() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let b = project_in(dir.path(), "b.snxprj");
        let mut recent = RecentProjects::default();
        recent.record(&a);
        recent.record(&b);
        assert!(recent.replace(&canonical(&a), &b));
        assert_eq!(recent.entries(), [canonical(&b)]);
    }

    /// The Start screen's time column: recording stamps the entry, the
    /// stamp follows a rename and goes with the entry when it is removed,
    /// falls off past the cap or the list is cleared.
    #[test]
    fn the_last_opened_time_follows_its_entry() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let b = project_in(dir.path(), "b.snxprj");
        let mut recent = RecentProjects::default();
        recent.record_at(&a, 100);
        recent.record_at(&b, 200);
        recent.record_at(&a, 300);
        assert_eq!(recent.opened_at(&canonical(&a)), Some(300));
        assert_eq!(recent.opened_at(&canonical(&b)), Some(200));

        let key = RecentProjects::spelling_of(&b);
        let renamed = dir.path().join("c.snxprj");
        std::fs::rename(&b, &renamed).expect("rename");
        assert!(recent.replace(&key, &renamed));
        assert_eq!(recent.opened_at(&key), None);
        assert_eq!(recent.opened_at(&canonical(&renamed)), Some(200));

        assert!(recent.remove(&canonical(&a)));
        assert_eq!(recent.opened_at(&canonical(&a)), None);
        for i in 0..MAX_RECENT_PROJECTS {
            recent.record_at(&project_in(dir.path(), &format!("p{i}.snxprj")), 400);
        }
        assert_eq!(recent.opened_at(&canonical(&renamed)), None, "fell off");
        assert_eq!(recent.opened_times().len(), MAX_RECENT_PROJECTS);
        recent.clear();
        assert!(recent.opened_times().is_empty());
    }

    /// A settings file written before the times were kept reads with no
    /// times; restored times attach to listed entries only.
    #[test]
    fn restored_times_attach_to_listed_entries_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let b = project_in(dir.path(), "b.snxprj");
        let mut recent = RecentProjects::from_paths([a.clone(), b.clone()]);
        assert_eq!(recent.opened_at(&canonical(&a)), None);
        recent.restore_opened([(a.clone(), 42), (dir.path().join("gone.snxprj"), 7)]);
        assert_eq!(recent.opened_at(&canonical(&a)), Some(42));
        assert_eq!(recent.opened_at(&canonical(&b)), None);
        assert_eq!(recent.opened_times().len(), 1);
    }

    /// #3749 (app-rest-3): an entry listed as given reads no disk; its
    /// spelling then takes its place and time, merging an entry already
    /// listed under that spelling, and the cap applies.
    #[test]
    fn an_entry_listed_as_given_takes_its_spelling_in_place() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let b = project_in(dir.path(), "b.snxprj");
        std::fs::create_dir(dir.path().join("sub")).expect("sub folder");
        let mut recent = RecentProjects::default();
        recent.record_at(&a, 100);
        recent.record_at(&b, 200);
        let given = dir.path().join("sub").join("..").join("a.snxprj");
        let before = CANONICALISED.with(std::cell::Cell::get);
        recent.record_as_given(&given, 300);
        assert_eq!(CANONICALISED.with(std::cell::Cell::get), before);
        assert_eq!(recent.entries()[0], given);
        let opened = recent.opened_at(&given).expect("stamped");
        assert_eq!(opened, 300);

        assert!(recent.respell(&given, canonical(&given)));
        assert_eq!(recent.entries(), [canonical(&a), canonical(&b)]);
        assert_eq!(recent.opened_at(&canonical(&a)), Some(opened));
        assert!(!recent.respell(&given, canonical(&a)), "no longer listed");

        for i in 0..MAX_RECENT_PROJECTS {
            recent.record_at(&project_in(dir.path(), &format!("p{i}.snxprj")), 400);
        }
        let c = project_in(dir.path(), "c.snxprj");
        recent.record_as_given(&c, 500);
        assert_eq!(recent.entries().len(), MAX_RECENT_PROJECTS + 1);
        assert!(recent.respell(&c, canonical(&c)));
        assert_eq!(recent.entries().len(), MAX_RECENT_PROJECTS);
        assert_eq!(recent.entries()[0], canonical(&c));
        assert_eq!(recent.opened_times().len(), MAX_RECENT_PROJECTS);
    }

    #[test]
    fn remove_and_clear_forget_entries() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = project_in(dir.path(), "a.snxprj");
        let mut recent = RecentProjects::default();
        recent.record(&a);
        assert!(recent.remove(&canonical(&a)));
        assert!(!recent.remove(&canonical(&a)));
        recent.record(&a);
        recent.clear();
        assert!(recent.entries().is_empty());
    }
}
