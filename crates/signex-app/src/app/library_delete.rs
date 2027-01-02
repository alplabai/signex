//! Which files and folders a library's delete takes, and which it leaves.
//!
//! A library is `<dir>/<name>.snxlib` plus known sub-folders of primitives
//! (`signex-library`, `adapters/local_git`). Delete moves the manifest, its
//! lock files and the files of known library kinds inside the known folders
//! to the OS bin, then removes each known folder that is empty once they are
//! gone (#2652: no file is removed permanently). Everything else (the
//! library's own folder, user files, `.git`, `.gitattributes`) stays and is
//! reported back. Planned here, done by the store (write-ledger.md, E2).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use signex_i18n::{RenderTranslatable, Translatable, ids};
use signex_io::{Listed, ListedKind};

use crate::app::state::scope::{CaseFold, path_key_with};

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
    folders.push((
        signex_library::datasheet_asset::DATASHEET_ASSET_DIR,
        &["pdf"],
    ));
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
    fold: CaseFold,
}

/// What a delete of the library at `manifest` takes besides it. `list` tells
/// what a folder holds, `None` when it cannot. A manifest directly in
/// `project_dir`, or in a folder another library or a project document
/// shares, gets no folder clean-up; nor does one whose folder cannot be
/// listed, since it may be shared.
pub(crate) fn plan(
    manifest: &Path,
    project_dir: &Path,
    fold: CaseFold,
    list: &impl Fn(&Path) -> Option<Vec<Listed>>,
) -> LibraryRemoval {
    let dir = manifest.parent().unwrap_or(Path::new(""));
    let listed = list(dir);
    let may_be_shared = (listed.as_ref()).is_none_or(|beside| is_shared(beside, manifest));
    let beside = listed.unwrap_or_default();
    // Named after this library, so safe to remove even beside a sibling.
    let sidecars = lock_sidecars(manifest);
    let mut files = plain_sidecars(&sidecars, &beside);
    let mut folders = Vec::new();
    let is_its_own = dir != project_dir && !may_be_shared;
    if is_its_own {
        for (path, extensions) in real_known_folders(dir, &beside, fold, list) {
            files.extend(known_files(&path, extensions, list));
            folders.push(path);
        }
        let parents = KNOWN_PARENTS.iter();
        folders.extend(parents.filter_map(|parent| real_folder(dir, &beside, parent, fold, list)));
    }
    LibraryRemoval {
        dir: is_its_own.then(|| dir.to_path_buf()),
        files,
        folders,
        sidecars,
        fold,
    }
}

/// The lock files there are among `beside`, the entries of their folder.
fn plain_sidecars(sidecars: &[PathBuf], beside: &[Listed]) -> Vec<PathBuf> {
    let mut plain = Vec::new();
    for sidecar in sidecars {
        let is_it = |entry: &&Listed| sidecar.file_name() == Some(OsStr::new(&entry.name));
        match beside.iter().find(is_it).map(|entry| entry.kind) {
            // Usually absent (a git library keeps its lock elsewhere).
            None => {}
            Some(ListedKind::File) => plain.push(sidecar.clone()),
            // A lock is a plain file; anything else there is not ours to move.
            Some(ListedKind::Folder | ListedKind::Other) => warn_sidecar(
                Translatable::new(ids::NOTICE_DELETE_SIDECAR_NOT_A_FILE),
                sidecar,
            ),
        }
    }
    plain
}

impl LibraryRemoval {
    /// What is still in the library's folder after the delete, the folder
    /// itself when nothing is. A lock file that stayed is told in Messages
    /// with `why_kept`'s reason and not listed again.
    pub(crate) fn left(
        &self,
        list: &impl Fn(&Path) -> Option<Vec<Listed>>,
        why_kept: impl Fn(&Path) -> Option<String>,
    ) -> Vec<PathBuf> {
        for sidecar in &self.sidecars {
            if let Some(error) = why_kept(sidecar) {
                let why = Translatable::new(ids::NOTICE_DELETE_SIDECAR_LEFT);
                warn_sidecar(why.arg("error", error), sidecar);
            }
        }
        let dir = self.dir.as_deref();
        let mut left = dir.map_or_else(Vec::new, |dir| left_in(dir, self.fold, list));
        left.retain(|path| !self.sidecars.contains(path));
        left
    }
}

fn warn_sidecar(why: Translatable, sidecar: &Path) {
    let why = why.arg("path", sidecar.display().to_string());
    crate::diagnostics::log_warning(why.render_en_us());
}

/// The known folders there are under `dir`, which holds `beside`.
fn real_known_folders(
    dir: &Path,
    beside: &[Listed],
    fold: CaseFold,
    list: &impl Fn(&Path) -> Option<Vec<Listed>>,
) -> Vec<(PathBuf, &'static [&'static str])> {
    (known_folders().into_iter())
        .filter_map(|(folder, extensions)| {
            Some((real_folder(dir, beside, folder, fold, list)?, extensions))
        })
        .collect()
}

/// `folder` under `dir`, which holds `beside`, when every level of it is a
/// folder itself, spelled as on disk. A link may lead outside the project:
/// never followed.
fn real_folder(
    dir: &Path,
    beside: &[Listed],
    folder: &str,
    fold: CaseFold,
    list: &impl Fn(&Path) -> Option<Vec<Listed>>,
) -> Option<PathBuf> {
    let mut names = folder.split('/');
    let top = dir.join(folder_named(beside, names.next()?, fold)?);
    names.try_fold(top, |at, name| {
        let inside = list(&at)?;
        Some(at.join(folder_named(&inside, name, fold)?))
    })
}

/// The folder among `entries` that `name` opens under the case policy `fold`.
fn folder_named<'a>(entries: &'a [Listed], name: &str, fold: CaseFold) -> Option<&'a str> {
    let key = |name: &str| path_key_with(Path::new(name), fold);
    let wanted = key(name);
    let mut folders = (entries.iter()).filter(|entry| entry.kind == ListedKind::Folder);
    let found = folders.find(|entry| key(&entry.name) == wanted)?;
    Some(&found.name)
}

/// Only plain files: a symlink or sub-directory is not ours to follow.
fn known_files(
    folder: &Path,
    extensions: &[&str],
    list: &impl Fn(&Path) -> Option<Vec<Listed>>,
) -> Vec<PathBuf> {
    let is_known = |path: &PathBuf| {
        let extension = path.extension().and_then(|e| e.to_str());
        extension.is_some_and(|e| extensions.iter().any(|k| k.eq_ignore_ascii_case(e)))
    };
    let mut files: Vec<_> = (list(folder).unwrap_or_default().into_iter())
        .filter(|entry| entry.kind == ListedKind::File)
        .map(|entry| folder.join(entry.name))
        .filter(is_known)
        .collect();
    files.sort();
    files
}

/// What `dir` still holds: each entry of a known folder, and each other
/// entry of `dir`; `dir` itself when it is empty.
fn left_in(
    dir: &Path,
    fold: CaseFold,
    list: &impl Fn(&Path) -> Option<Vec<Listed>>,
) -> Vec<PathBuf> {
    let paths = |folder: &Path, entries: &[Listed]| -> Vec<PathBuf> {
        let names = entries.iter().map(|entry| &entry.name);
        names.map(|name| folder.join(name)).collect()
    };
    let beside = list(dir).unwrap_or_default();
    let mut left: Vec<PathBuf> = (real_known_folders(dir, &beside, fold, list).iter())
        .flat_map(|(folder, _)| paths(folder, &list(folder).unwrap_or_default()))
        .collect();
    for path in paths(dir, &beside) {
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

/// Does the folder of `manifest`, which holds `beside`, hold a project or
/// design document (`.snxprj`, `.snxsch`, `.snxpcb`) or another library's
/// manifest? Its sub-folders are then not this library's to clean up.
fn is_shared(beside: &[Listed], manifest: &Path) -> bool {
    beside.iter().any(|entry| {
        let name = Path::new(&entry.name);
        let is = |ext: &&str| crate::app::file_extension::has_extension(name, ext);
        ["snxprj", "snxsch", "snxpcb"].iter().any(is)
            || (is(&"snxlib") && manifest.file_name() != Some(name.as_os_str()))
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::test_scope::OwnLines;

    /// What the folder holds on the disk, as the native store lists it.
    fn on_disk(folder: &Path) -> Option<Vec<Listed>> {
        let entries = fs::read_dir(folder).ok()?;
        let listed = entries.map(|entry| {
            let entry = entry.expect("an entry");
            let of = entry.file_type().expect("its type");
            Listed {
                name: entry.file_name().into_string().expect("a UTF-8 name"),
                kind: match (of.is_file(), of.is_dir()) {
                    (true, _) => ListedKind::File,
                    (_, true) => ListedKind::Folder,
                    _ => ListedKind::Other,
                },
            }
        });
        Some(listed.collect())
    }

    /// The plan for `manifest` in a project whose folder is another one.
    fn planned(manifest: &Path) -> LibraryRemoval {
        plan(
            manifest,
            Path::new("/project"),
            CaseFold::PRESERVE,
            &on_disk,
        )
    }

    /// Take what the plan names off the disk as the store does, a folder only
    /// when it is empty; the paths left on disk.
    fn deleted(manifest: &Path) -> Vec<PathBuf> {
        let removal = planned(manifest);
        fs::remove_file(manifest).expect("the manifest");
        for file in &removal.files {
            fs::remove_file(file).expect("a planned file");
        }
        let _kept: Vec<_> = removal.folders.iter().map(fs::remove_dir).collect();
        removal.left(&on_disk, |_| None)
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

        let removal = planned(&manifest);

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

        let left = deleted(&dir.join("lib.snxlib"));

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

        deleted(&dir.join("lib.snxlib"));

        assert!(dir.join("models/x.step").exists());
        assert!(!dir.join("3dmodels").exists());
    }

    #[test]
    fn a_folder_with_a_project_file_or_the_projects_own_is_not_cleaned() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let manifest = tmp.path().join("lib.snxlib");
        fs::write(&manifest, b"m").unwrap();
        assert!(planned(&manifest).dir.is_some());
        let in_project = plan(&manifest, tmp.path(), CaseFold::PRESERVE, &on_disk);
        assert!(in_project.dir.is_none());
        fs::write(tmp.path().join("P.SNXPRJ"), b"p").unwrap();
        assert!(planned(&manifest).dir.is_none(), "in any letter case");
    }

    #[test]
    fn an_emptied_library_folder_stays_and_is_listed() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(dir.join("footprints")).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        fs::write(dir.join("footprints/f.snxfpt"), b"f").unwrap();

        let left = deleted(&dir.join("lib.snxlib"));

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

        let left = deleted(&dir.join("A.snxlib"));

        assert!(!dir.join("A.snxlib").exists());
        assert!(dir.join("B.snxlib").exists());
        assert!(dir.join("symbols/b.snxsym").exists());
        assert!(left.is_empty(), "{left:?}");
    }

    /// A folder that cannot be listed may hold another library: nothing of it
    /// is taken, and it is asked for once.
    #[test]
    fn a_folder_that_cannot_be_listed_is_treated_as_shared() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("libs");
        fs::create_dir_all(dir.join("symbols")).unwrap();
        fs::write(dir.join("A.snxlib"), b"a").unwrap();
        fs::write(dir.join("symbols/b.snxsym"), b"s").unwrap();
        let asked = std::cell::Cell::new(0);
        let list = |folder: &Path| {
            asked.set(asked.get() + 1);
            on_disk(folder).filter(|_| folder != dir)
        };

        let project = Path::new("/project");
        let removal = plan(&dir.join("A.snxlib"), project, CaseFold::PRESERVE, &list);

        assert!(removal.dir.is_none());
        assert!(removal.files.is_empty() && removal.folders.is_empty());
        assert_eq!(asked.get(), 1);
    }

    /// Where the folder folds case, `Symbols` is the library's `symbols`;
    /// where it does not, it is another folder.
    #[test]
    fn a_known_folder_is_found_as_the_disk_folds_case() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        let symbols = dir.join("Symbols");
        fs::create_dir_all(&symbols).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        fs::write(symbols.join("a.snxsym"), b"s").unwrap();
        let folders = |fold| {
            let project = Path::new("/project");
            plan(&dir.join("lib.snxlib"), project, fold, &on_disk).folders
        };

        assert_eq!(folders(CaseFold::FOLD), [symbols]);
        assert!(folders(CaseFold::PRESERVE).is_empty());
    }

    #[test]
    fn the_libraries_own_lock_files_go() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        fs::write(dir.join(".lib.snxlib.signex-writelock"), b"").unwrap();
        fs::write(dir.join(".lib.snxlib.signex-writelock.queue"), b"").unwrap();

        let left = deleted(&dir.join("lib.snxlib"));

        assert_eq!(left, [dir], "only the folder is left");
    }

    #[test]
    fn a_lock_file_that_cannot_be_removed_is_reported_once_with_its_reason() {
        let caught = OwnLines::begin();
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("lib");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lib.snxlib"), b"m").unwrap();
        // A directory where the lock file belongs: `remove_file` fails on it
        // for a reason other than "absent".
        let stuck = dir.join(".lib.snxlib.signex-writelock");
        fs::create_dir_all(&stuck).unwrap();

        let left = deleted(&dir.join("lib.snxlib"));

        assert!(!left.contains(&stuck), "listed twice: {left:?}");
        let shown = stuck.display().to_string();
        assert!(
            caught
                .lines()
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

        let left = deleted(&dir.join("lib.snxlib"));

        assert!(shared.join("x.snxsym").exists());
        assert!(left.contains(&dir.join("symbols")));
    }
}
