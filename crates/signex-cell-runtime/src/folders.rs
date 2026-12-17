//! The project folders cells use, made and read without following a link
//! a received project may have planted (security review 2026-11-27, M3):
//! `notebook/`, `notebook/cell-output/`, `.signex/` and `.signex/cells/`
//! must each be a real
//! folder, not a link or a junction, before a cell runs, and the app makes
//! its own folders under `.signex/` one real folder at a time.

use std::io;
use std::path::{Path, PathBuf};

use signex_notebook::cell::{CELL_WRITE_FOLDERS, HelperIssue, WorkerProblem};

/// The folders a cell reads and writes through, checked before each run.
pub const CELL_FOLDERS: [&str; 4] = [
    "notebook",
    "notebook/cell-output",
    ".signex",
    ".signex/cells",
];

/// `relative` (a `/`-separated path such as `notebook/cell-output`) under
/// `project`, one part at a time, so a path the app names to the person
/// has the platform's own separators throughout (no `notebook/cell-output\x`
/// on Windows).
pub fn project_path(project: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(project.to_path_buf(), |path, part| path.join(part))
}

/// The first of [`CELL_FOLDERS`] under `project` that is a link (a
/// junction on Windows) or not a folder; `None` when each is a real folder
/// or not there yet.
pub fn linked_cell_folder(project: &Path) -> Option<PathBuf> {
    CELL_FOLDERS
        .iter()
        .map(|folder| project_path(project, folder))
        .find(|path| match std::fs::symlink_metadata(path) {
            Ok(meta) => meta.file_type().is_symlink() || !meta.is_dir(),
            Err(_) => false,
        })
}

/// Make `relative` (a `/`-separated path) under `project`, one folder at a
/// time, refusing at the first part that is a link or not a folder, so
/// nothing is made through a planted link. The folder made.
pub fn make_real_folder(project: &Path, relative: &str) -> io::Result<PathBuf> {
    let mut path = project.to_path_buf();
    for part in relative.split('/').filter(|part| !part.is_empty()) {
        if part == "." || part == ".." {
            return Err(io::Error::other(format!("{relative} is not a plain path")));
        }
        path.push(part);
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                return Err(io::Error::other(format!(
                    "{} is a link or not a folder; nothing is written through it",
                    path.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match std::fs::create_dir(&path) {
                    Ok(()) => {}
                    // Made meanwhile: checked again on the next part's turn.
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        let meta = std::fs::symlink_metadata(&path)?;
                        if meta.file_type().is_symlink() || !meta.is_dir() {
                            return Err(io::Error::other(format!(
                                "{} is a link or not a folder",
                                path.display()
                            )));
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(path)
}

/// Whether the file at `path` is a link (it is then neither read nor
/// written through).
pub fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// The most entries [`hard_linked_file`] looks at; past it no cell runs.
pub const MAX_CHECKED_ENTRIES: usize = 200_000;

/// Fail closed when a cell's write folders hold a file with another name
/// (a hard link, `st_nlink > 1`), as a received project can bring one
/// (tar, rsync -H, cp -a): Landlock holds paths, and a write to that file
/// lands on its other name, the notebook perhaps (review of the
/// 2026-11-28 rulings, M1). Walks [`CELL_WRITE_FOLDERS`] without following
/// a link, one folder at a time; a folder or entry that cannot be read, or
/// more than [`MAX_CHECKED_ENTRIES`] entries, also stops the run. A cell
/// makes no link itself, native code included: the seccomp allow-list has
/// no `link`, `linkat`, `symlink` or `symlinkat`, the hook refuses
/// `os.link`, and `notebook/` has no `REFER` or `MakeReg` right (the write
/// folders have `REFER` among themselves, which no link call reaches), so
/// this check before the run is what holds.
pub fn hard_linked_file(project: &Path) -> Result<(), WorkerProblem> {
    looked_twice(&Disk(|_: &Path| {}), project)
}

/// One look at the write folders for a hard link, called through this trait
/// so the check's file access has one place.
trait LinkedFiles {
    fn look(&self, project: &Path) -> Result<(), WorkerProblem>;
}

/// The real file system. The closure is told each path just after it is
/// listed and before it is looked at (a test removes a file there).
struct Disk<F>(F);

impl<F: Fn(&Path)> LinkedFiles for Disk<F> {
    fn look(&self, project: &Path) -> Result<(), WorkerProblem> {
        let unreadable = |path: &Path| WorkerProblem::HelperFiles {
            path: path.display().to_string(),
            issue: HelperIssue::Unreadable,
        };
        let mut seen = 0usize;
        let mut folders: Vec<PathBuf> = CELL_WRITE_FOLDERS
            .iter()
            .map(|folder| project_path(project, folder))
            .filter(|folder| std::fs::symlink_metadata(folder).is_ok())
            .collect();
        while let Some(folder) = folders.pop() {
            let entries = std::fs::read_dir(&folder).map_err(|_| unreadable(&folder))?;
            for entry in entries {
                let entry = entry.map_err(|_| unreadable(&folder))?;
                seen += 1;
                if seen > MAX_CHECKED_ENTRIES {
                    return Err(WorkerProblem::HelperFiles {
                        path: folder.display().to_string(),
                        issue: HelperIssue::TooMany,
                    });
                }
                let path = entry.path();
                (self.0)(&path);
                let meta = std::fs::symlink_metadata(&path).map_err(|_| unreadable(&path))?;
                if meta.is_dir() {
                    folders.push(path);
                } else if link_count(&meta) > 1 {
                    return Err(WorkerProblem::HardLinkedFile {
                        path: path.display().to_string(),
                    });
                }
            }
        }
        Ok(())
    }
}

/// Look, and once more when the look failed as unreadable; any other
/// outcome stands. A file removed between being listed and looked at fails
/// one look; the next does not list it. A file that stays unreadable fails
/// both.
fn looked_twice(files: &impl LinkedFiles, project: &Path) -> Result<(), WorkerProblem> {
    match files.look(project) {
        Err(WorkerProblem::HelperFiles {
            issue: HelperIssue::Unreadable,
            ..
        }) => files.look(project),
        outcome => outcome,
    }
}

/// How many names the file has (1 where the OS does not say).
#[cfg(unix)]
pub(crate) fn link_count(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    meta.nlink()
}

#[cfg(not(unix))]
pub(crate) fn link_count(_meta: &std::fs::Metadata) -> u64 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_folders_are_made_one_at_a_time() {
        let project = tempfile::tempdir().unwrap();
        let made = make_real_folder(project.path(), ".signex/cells/tmp").unwrap();
        assert!(made.is_dir());
        assert_eq!(linked_cell_folder(project.path()), None);
        assert!(make_real_folder(project.path(), ".signex/../x").is_err());
    }

    /// M3: a received project's `.signex/cells` (or `notebook/`) that is a
    /// link out: the run refuses, and nothing is made at its target.
    #[cfg(unix)]
    #[test]
    fn a_planted_link_is_found_and_nothing_is_made_through_it() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join(".signex")).unwrap();
        std::os::unix::fs::symlink(outside.path(), project.path().join(".signex/cells")).unwrap();
        assert_eq!(
            linked_cell_folder(project.path()),
            Some(project.path().join(".signex/cells"))
        );
        assert!(make_real_folder(project.path(), ".signex/cells/tmp").is_err());
        assert!(!outside.path().join("tmp").exists(), "nothing made outside");
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), other.path().join("notebook")).unwrap();
        assert_eq!(
            linked_cell_folder(other.path()),
            Some(other.path().join("notebook"))
        );
        let file = other.path().join("f");
        std::os::unix::fs::symlink(outside.path(), &file).unwrap();
        assert!(is_link(&file));
    }

    /// Caner, 2026-11-28: `notebook/cell-output/`, the folder a cell writes
    /// in, is made one real folder at a time, and a link planted there (or
    /// at `notebook/`) is found: no run, and nothing made at its target.
    #[cfg(unix)]
    #[test]
    fn the_cell_output_folder_is_real_or_no_cell_runs() {
        let project = tempfile::tempdir().unwrap();
        let made = make_real_folder(project.path(), "notebook/cell-output").unwrap();
        assert_eq!(made, project.path().join("notebook/cell-output"));
        assert_eq!(linked_cell_folder(project.path()), None);
        let planted = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(planted.path().join("notebook")).unwrap();
        let output = planted.path().join("notebook/cell-output");
        std::os::unix::fs::symlink(outside.path(), &output).unwrap();
        assert_eq!(linked_cell_folder(planted.path()), Some(output));
        assert!(make_real_folder(planted.path(), "notebook/cell-output/x").is_err());
        assert!(!outside.path().join("x").exists(), "nothing made outside");
        // A file where the folder belongs is not a folder either.
        let file = tempfile::tempdir().unwrap();
        std::fs::create_dir(file.path().join("notebook")).unwrap();
        std::fs::write(file.path().join("notebook/cell-output"), "x").unwrap();
        assert!(linked_cell_folder(file.path()).is_some());
        assert!(make_real_folder(file.path(), "notebook/cell-output").is_err());
    }

    /// Review of the 2026-11-28 rulings, M1: a hard link a received project
    /// brought into a write folder stops the run, named; one in
    /// `.signex/cells/` too; a plain file does not.
    #[cfg(unix)]
    #[test]
    fn a_hard_linked_file_in_a_write_folder_stops_the_run() {
        let project = tempfile::tempdir().unwrap();
        make_real_folder(project.path(), "notebook/cell-output").unwrap();
        make_real_folder(project.path(), ".signex/cells").unwrap();
        let notebook = project.path().join("notebook/design.snxnbk");
        std::fs::write(&notebook, "= Notes\n").unwrap();
        std::fs::write(project.path().join("notebook/cell-output/plain.csv"), "x\n").unwrap();
        assert_eq!(hard_linked_file(project.path()), Ok(()));
        for planted in [
            "notebook/cell-output/planted.csv",
            ".signex/cells/planted.csv",
        ] {
            let path = project.path().join(planted);
            std::fs::hard_link(&notebook, &path).unwrap();
            assert_eq!(
                hard_linked_file(project.path()),
                Err(WorkerProblem::HardLinkedFile {
                    path: path.display().to_string()
                }),
                "{planted}"
            );
            std::fs::remove_file(&path).unwrap();
        }
        assert_eq!(hard_linked_file(project.path()), Ok(()));
    }

    /// A folder it cannot read stops the run, named, rather than passing.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_write_folder_stops_the_run() {
        use std::os::unix::fs::PermissionsExt as _;
        if running_as_root() {
            eprintln!("skipped: root reads every folder");
            return;
        }
        let project = tempfile::tempdir().unwrap();
        let locked = make_real_folder(project.path(), "notebook/cell-output/locked").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let checked = hard_linked_file(project.path());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(
            matches!(
                checked,
                Err(WorkerProblem::HelperFiles {
                    issue: HelperIssue::Unreadable,
                    ..
                })
            ),
            "{checked:?}"
        );
    }

    /// A file removed between being listed and looked at is no reason to
    /// refuse the run: the real check is made once more, and the file is
    /// not listed the second time.
    #[test]
    fn a_file_that_vanishes_after_it_is_listed_does_not_refuse_the_run() {
        let project = tempfile::tempdir().unwrap();
        let folder = make_real_folder(project.path(), "notebook/cell-output").unwrap();
        let vanishing = folder.join("vanishing.csv");
        std::fs::write(&vanishing, "x\n").unwrap();
        std::fs::write(folder.join("stays.csv"), "x\n").unwrap();
        let removed = std::cell::Cell::new(0);
        let checked = looked_twice(
            &Disk(|path: &Path| {
                if path == vanishing {
                    removed.set(removed.get() + 1);
                    let _gone = std::fs::remove_file(path);
                }
            }),
            project.path(),
        );
        assert_eq!(checked, Ok(()));
        assert_eq!(
            removed.get(),
            1,
            "the first look listed it, the second did not"
        );
    }

    /// A hard link is not retried: the first look names it and ends.
    #[cfg(unix)]
    #[test]
    fn a_hard_link_is_named_by_the_first_look_and_not_retried() {
        let project = tempfile::tempdir().unwrap();
        let folder = make_real_folder(project.path(), "notebook/cell-output").unwrap();
        std::fs::write(folder.join("a.csv"), "x\n").unwrap();
        std::fs::hard_link(folder.join("a.csv"), folder.join("b.csv")).unwrap();
        let listed = std::cell::Cell::new(0);
        let checked = looked_twice(
            &Disk(|_: &Path| listed.set(listed.get() + 1)),
            project.path(),
        );
        assert!(
            matches!(checked, Err(WorkerProblem::HardLinkedFile { .. })),
            "{checked:?}"
        );
        assert_eq!(listed.get(), 1, "one look, which ended at the first name");
    }

    #[cfg(unix)]
    fn running_as_root() -> bool {
        // SAFETY: geteuid only reads the process's credentials.
        unsafe { libc::geteuid() == 0 }
    }
}
