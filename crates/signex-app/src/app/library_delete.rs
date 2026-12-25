//! Which files and folders a library's delete takes, and which it leaves.
//!
//! A library is `<dir>/<name>.snxlib` plus known sub-folders of primitives
//! (`signex-library`, `adapters/local_git`). Delete moves the manifest, its
//! lock files and the files of known library kinds inside the known folders
//! to the OS bin, then removes each known folder that is empty once they are
//! gone (#2652: no file is removed permanently). Everything else (the
//! library's own folder, user files, `.git`, `.gitattributes`) stays and is
//! reported back. Planned here, done by the store (write-ledger.md, E2).

use std::fs;
use std::path::{Path, PathBuf};

use signex_i18n::{RenderTranslatable, Translatable, ids};

/// Extensions of the files that may be removed from a library sub-folder.
fn folder_extensions(folder: &str) -> &'static [&'static str] {
    match folder {
        "symbols" => &["snxsym"],
        "footprints" => &["snxfpt"],
        "sims" => &["snxsim"],
        "3dmodels" => &["step", "stp", "wrl", "iges"],
        "classes" => &["snxcls", "toml"],
        _ => &[],
    }
}

/// Known sub-folders (relative to the library folder) and the extensions of
/// the files that may be removed from them: the library crate's own folder
/// list plus the datasheet assets. A project's own `models` is not here.
pub(crate) fn known_folders() -> Vec<(&'static str, &'static [&'static str])> {
    let mut folders: Vec<_> = signex_library::adapters::local_git::LIBRARY_SUBFOLDERS
        .iter()
        .map(|f| (*f, folder_extensions(f)))
        .collect();
    folders.push(("assets/datasheets", &["pdf"]));
    folders
}

/// Parent folders emptied last, innermost first.
const KNOWN_PARENTS: &[&str] = &["assets"];

/// What goes with a library's manifest.
pub(crate) struct LibraryRemoval {
    /// The folder cleaned up after it: `None` leaves every folder alone (the
    /// folder is the project's, or another library shares it).
    pub dir: Option<PathBuf>,
    /// The manifest's lock files, then the known files of the known folders.
    pub files: Vec<PathBuf>,
    /// The folders that go once they are empty, innermost first.
    pub folders: Vec<PathBuf>,
    sidecars: Vec<PathBuf>,
}

/// What a delete of the library at `manifest` takes besides it.
pub(crate) fn plan(manifest: &Path, library_dir: Option<&Path>) -> LibraryRemoval {
    // Named after this library, so safe to remove even beside a sibling.
    let sidecars = lock_sidecars(manifest);
    let mut files = Vec::new();
    for sidecar in &sidecars {
        // Usually absent (a git library keeps its lock elsewhere).
        let Ok(meta) = fs::symlink_metadata(sidecar) else {
            continue;
        };
        // A lock is a plain file; anything else there is not ours to move.
        if meta.is_file() {
            files.push(sidecar.clone());
        } else {
            warn_sidecar(
                Translatable::new(ids::NOTICE_DELETE_SIDECAR_NOT_A_FILE),
                sidecar,
            );
        }
    }
    let mut folders = Vec::new();
    if let Some(dir) = library_dir {
        for (path, extensions) in real_known_folders(dir) {
            files.extend(known_files(&path, extensions));
            folders.push(path);
        }
        let parents = KNOWN_PARENTS.iter().map(|parent| dir.join(parent));
        folders.extend(parents.filter(|parent| is_real_dir(parent)));
    }
    LibraryRemoval {
        dir: library_dir.map(Path::to_path_buf),
        files,
        folders,
        sidecars,
    }
}

impl LibraryRemoval {
    /// What is still in the library's folder after the delete, the folder
    /// itself when nothing is. A lock file that stayed is told in Messages
    /// with `why_kept`'s reason and not listed again.
    pub(crate) fn left(&self, why_kept: impl Fn(&Path) -> Option<String>) -> Vec<PathBuf> {
        for sidecar in &self.sidecars {
            if let Some(error) = why_kept(sidecar) {
                let why = Translatable::new(ids::NOTICE_DELETE_SIDECAR_LEFT);
                warn_sidecar(why.arg("error", error), sidecar);
            }
        }
        let mut left = self.dir.as_deref().map_or_else(Vec::new, left_in);
        left.retain(|path| !self.sidecars.contains(path));
        left
    }
}

fn warn_sidecar(why: Translatable, sidecar: &Path) {
    let why = why.arg("path", sidecar.display().to_string());
    crate::diagnostics::log_warning(why.render_en_us());
}

/// The known folders there are under `dir`. A link may lead outside the
/// project: never followed.
fn real_known_folders(dir: &Path) -> Vec<(PathBuf, &'static [&'static str])> {
    let mut found = Vec::new();
    for (folder, extensions) in known_folders() {
        let path = dir.join(folder);
        let top = dir.join(folder.split('/').next().unwrap_or(folder));
        if is_real_dir(&top) && is_real_dir(&path) {
            found.push((path, extensions));
        }
    }
    found
}

/// Only plain files: a symlink or sub-directory is not ours to follow.
fn known_files(folder: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let is_known = |path: &PathBuf| {
        let extension = path.extension().and_then(|e| e.to_str());
        extension.is_some_and(|e| extensions.iter().any(|k| k.eq_ignore_ascii_case(e)))
    };
    let mut files: Vec<_> = (entries_of(folder).into_iter())
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .map(|entry| entry.path())
        .filter(is_known)
        .collect();
    files.sort();
    files
}

fn entries_of(folder: &Path) -> Vec<fs::DirEntry> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries.flatten().collect()
}

/// What `dir` still holds: each entry of a known folder, and each other
/// entry of `dir`; `dir` itself when it is empty.
fn left_in(dir: &Path) -> Vec<PathBuf> {
    let paths = |folder: &Path| entries_of(folder).into_iter().map(|entry| entry.path());
    let mut left: Vec<PathBuf> = (real_known_folders(dir).iter())
        .flat_map(|(folder, _)| paths(folder))
        .collect();
    for path in paths(dir) {
        if !left.iter().any(|inside| inside.starts_with(&path)) {
            left.push(path);
        }
    }
    if left.is_empty() {
        left.push(dir.to_path_buf());
    }
    left.sort();
    left
}

/// The no-VCS write lock and its queue beside `manifest`. A lock kept under
/// `.git` is left to the repository.
fn lock_sidecars(manifest: &Path) -> Vec<PathBuf> {
    let lock = signex_library::write_lock_path(manifest);
    if lock.parent() != manifest.parent() {
        return Vec::new();
    }
    let mut queue = lock.clone().into_os_string();
    queue.push(".queue");
    vec![lock, PathBuf::from(queue)]
}

/// Does `dir` hold a project or design document (`.snxprj`, `.snxsch`,
/// `.snxpcb`)? Its sub-folders are the project's, never a library's to clean.
pub(crate) fn holds_project_files(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let path = e.path();
            ["snxprj", "snxsch", "snxpcb"]
                .iter()
                .any(|ext| crate::app::file_extension::has_extension(&path, ext))
        })
    })
}

/// Does `dir` hold a library manifest other than `manifest`? Such a folder's
/// sub-folders are shared, so none of them is this library's to clean up.
pub(crate) fn holds_other_library(dir: &Path, manifest: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            let path = e.path();
            path != manifest && crate::app::file_extension::has_extension(&path, "snxlib")
        })
    })
}

/// A real directory: not a symlink or junction leading somewhere else.
fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Take what the plan names off the disk as the store does, a folder only
    /// when it is empty; the paths left on disk.
    fn deleted(manifest: &Path, library_dir: Option<&Path>) -> Vec<PathBuf> {
        let removal = plan(manifest, library_dir);
        fs::remove_file(manifest).expect("the manifest");
        for file in &removal.files {
            fs::remove_file(file).expect("a planned file");
        }
        let _kept: Vec<_> = removal.folders.iter().map(fs::remove_dir).collect();
        removal.left(|_| None)
    }

    /// #2652: the lock files, the known files, then their folders from the
    /// inside out; the library's own folder is never planned.
    #[test]
    fn the_plan_names_the_lock_files_the_known_files_and_the_known_folders() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(dir.join("symbols")).unwrap();
        fs::create_dir_all(dir.join("assets/datasheets")).unwrap();
        let manifest = dir.join("lib.snxlib");
        let files = [
            ".lib.snxlib.signex-writelock",
            ".lib.snxlib.signex-writelock.queue",
            "symbols/a.snxsym",
            "assets/datasheets/h.pdf",
        ];
        for file in files.iter().chain(&["lib.snxlib", "symbols/notes.txt"]) {
            fs::write(dir.join(file), b"x").unwrap();
        }

        let removal = plan(&manifest, Some(&dir));

        assert_eq!(removal.files, files.map(|file| dir.join(file)));
        let folders = ["symbols", "assets/datasheets", "assets"];
        assert_eq!(removal.folders, folders.map(|folder| dir.join(folder)));
    }

    #[test]
    fn unknown_files_survive_and_known_ones_go() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(dir.join("symbols")).unwrap();
        fs::create_dir_all(dir.join("assets/datasheets")).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        fs::write(dir.join("symbols/a.snxsym"), b"s").unwrap();
        fs::write(dir.join("symbols/notes.txt"), b"mine").unwrap();
        fs::write(dir.join("assets/datasheets/h.pdf"), b"p").unwrap();
        fs::write(dir.join("README.md"), b"mine").unwrap();

        let left = deleted(&dir.join("lib.snxlib"), Some(&dir));

        assert!(!dir.join("lib.snxlib").exists());
        assert!(!dir.join("symbols/a.snxsym").exists());
        assert!(!dir.join("assets").exists());
        assert_eq!(fs::read(dir.join("symbols/notes.txt")).unwrap(), b"mine");
        assert_eq!(fs::read(dir.join("README.md")).unwrap(), b"mine");
        assert!(left.contains(&dir.join("README.md")));
    }

    #[test]
    fn project_models_beside_the_library_survive() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("hw");
        fs::create_dir_all(dir.join("models")).unwrap();
        fs::create_dir_all(dir.join("3dmodels")).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        fs::write(dir.join("models/x.step"), b"pcb").unwrap();
        fs::write(dir.join("3dmodels/y.step"), b"lib").unwrap();

        deleted(&dir.join("lib.snxlib"), Some(&dir));

        assert!(dir.join("models/x.step").exists());
        assert!(!dir.join("3dmodels").exists());
    }

    #[test]
    fn a_project_file_is_detected_case_insensitively() {
        let tmp = tempfile::tempdir().expect("tempdir");
        assert!(!holds_project_files(tmp.path()));
        fs::write(tmp.path().join("P.SNXPRJ"), b"p").unwrap();
        assert!(holds_project_files(tmp.path()));
    }

    #[test]
    fn an_emptied_library_folder_stays_and_is_listed() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(dir.join("footprints")).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        fs::write(dir.join("footprints/f.snxfpt"), b"f").unwrap();

        let left = deleted(&dir.join("lib.snxlib"), Some(&dir));

        assert!(!dir.join("footprints").exists());
        assert_eq!(left, [dir]);
    }

    #[test]
    fn a_sibling_library_keeps_its_files() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("libs");
        fs::create_dir_all(dir.join("symbols")).unwrap();
        fs::write(dir.join("A.snxlib"), b"a").unwrap();
        fs::write(dir.join("B.snxlib"), b"b").unwrap();
        fs::write(dir.join("symbols/b.snxsym"), b"s").unwrap();
        assert!(holds_other_library(&dir, &dir.join("A.snxlib")));

        let left = deleted(&dir.join("A.snxlib"), None);

        assert!(!dir.join("A.snxlib").exists());
        assert!(dir.join("B.snxlib").exists());
        assert!(dir.join("symbols/b.snxsym").exists());
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn the_libraries_own_lock_files_go() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        fs::write(dir.join(".lib.snxlib.signex-writelock"), b"").unwrap();
        fs::write(dir.join(".lib.snxlib.signex-writelock.queue"), b"").unwrap();

        let left = deleted(&dir.join("lib.snxlib"), Some(&dir));

        assert_eq!(left, [dir], "only the folder is left");
    }

    #[test]
    fn a_lock_file_that_cannot_be_removed_is_reported_once_with_its_reason() {
        let _ = crate::diagnostics::init_logging();
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        // A directory where the lock file belongs: `remove_file` fails on it
        // for a reason other than "absent".
        let stuck = dir.join(".lib.snxlib.signex-writelock");
        fs::create_dir_all(&stuck).unwrap();

        let left = deleted(&dir.join("lib.snxlib"), Some(&dir));

        assert!(!left.contains(&stuck), "listed twice: {left:?}");
        let shown = stuck.display().to_string();
        assert!(
            crate::diagnostics::recent_entries()
                .iter()
                .any(|e| e.message.contains(&shown) && e.message.contains("Could not remove")),
            "the failure reaches Messages with its path"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_is_not_followed() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let shared = tmp.path().join("shared");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(shared.join("x.snxsym"), b"s").unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        std::os::unix::fs::symlink(&shared, dir.join("symbols")).unwrap();

        let left = deleted(&dir.join("lib.snxlib"), Some(&dir));

        assert!(shared.join("x.snxsym").exists());
        assert!(left.contains(&dir.join("symbols")));
    }
}
