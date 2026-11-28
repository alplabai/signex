//! The project folders cells use, made and read without following a link
//! a received project may have planted (security review 2026-11-27, M3):
//! `notebook/`, `notebook/cell-output/`, `.signex/` and `.signex/cells/`
//! must each be a real
//! folder, not a link or a junction, before a cell runs, and the app makes
//! its own folders under `.signex/` one real folder at a time.

use std::io;
use std::path::{Path, PathBuf};

/// The folders a cell reads and writes through, checked before each run.
pub const CELL_FOLDERS: [&str; 4] = [
    "notebook",
    "notebook/cell-output",
    ".signex",
    ".signex/cells",
];

/// The first of [`CELL_FOLDERS`] under `project` that is a link (a
/// junction on Windows) or not a folder; `None` when each is a real folder
/// or not there yet.
pub fn linked_cell_folder(project: &Path) -> Option<PathBuf> {
    CELL_FOLDERS
        .iter()
        .map(|folder| project.join(folder))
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
}
