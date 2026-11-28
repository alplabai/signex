//! What a run left in the folders a cell may write (`notebook/` and
//! `.signex/cells/`), looked at without following a link: before the run,
//! while it runs and after it (security review 2, major 2 and minors 4
//! and 9). The hook refuses a Signex document, a link, a FIFO or a device
//! there, but native code inside a cell passes the hook; this is the check
//! that does not depend on it. A new link, FIFO, device or socket (never
//! the person's data) is removed; a new Signex document is never deleted,
//! since the person may have made it while the cell ran (a chapter, an
//! attachment, a copy from the file manager): it is moved into the run's
//! quarantine folder and named with its new place. Either fails the cell.
//! The main notebook and every file the app has open are never touched; a
//! Signex document changed in place or gone is named, not moved. All the
//! cell folders' bytes count, and a run (every cell of it) may grow them
//! by [`CellLimits::WRITE_GROWTH_BYTES`] at most.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_notebook::cell::{CELL_WRITE_FOLDERS, MovedFile, WorkerProblem};
use signex_notebook::{DEFAULT_NOTEBOOK_FILE, NOTEBOOK_DIR};

use crate::CellLimits;
use crate::folders::{is_link, make_real_folder};

/// Where the sweep moves a Signex document a run left, inside the project:
/// `<QUARANTINE>/<run>/<its path in the project>`. Outside every folder a
/// cell may write (Landlock and the hook keep it read-only to cells), so no
/// later cell changes or removes what was put there (review 3, M1 and M2).
pub const QUARANTINE: &str = ".signex/quarantine";

/// The most entries one look walks; past it the rest is not counted, and
/// the folders count as over their quota.
const MAX_ENTRIES: usize = 200_000;

/// What an entry is, by its own type (a link is not followed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A Signex document (`*.snx*`), file or folder.
    Document,
    Link,
    /// A FIFO, a device or a socket.
    Special,
}

/// One entry a cell may not make, as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mark {
    kind: Kind,
    len: u64,
    modified: Option<SystemTime>,
    identity: u64,
}

/// The cell folders as a run found them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    marks: BTreeMap<PathBuf, Mark>,
    /// The bytes of every regular file.
    pub(crate) bytes: u64,
    /// The walk stopped at [`MAX_ENTRIES`].
    pub(crate) cut: bool,
}

/// The cell folders of `project` now.
pub(crate) fn look(project: &Path) -> Snapshot {
    let mut snapshot = Snapshot::default();
    let mut seen = 0usize;
    for folder in CELL_WRITE_FOLDERS {
        walk(&project.join(folder), &mut snapshot, &mut seen);
    }
    snapshot
}

/// Every entry under `dir`, none skipped: every byte under the write roots
/// counts.
fn walk(dir: &Path, snapshot: &mut Snapshot, seen: &mut usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        *seen += 1;
        if *seen > MAX_ENTRIES {
            snapshot.cut = true;
            return;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let kind = kind_of(&path, &meta);
        if meta.is_file() {
            snapshot.bytes = snapshot.bytes.saturating_add(meta.len());
        }
        if let Some(kind) = kind {
            let mark = Mark {
                kind,
                len: meta.len(),
                modified: meta.modified().ok(),
                identity: identity(&meta),
            };
            snapshot.marks.insert(path.clone(), mark);
        }
        if meta.is_dir() && kind != Some(Kind::Document) {
            walk(&path, snapshot, seen);
        }
    }
}

fn kind_of(path: &Path, meta: &std::fs::Metadata) -> Option<Kind> {
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        return Some(Kind::Link);
    }
    if is_special(&file_type) {
        return Some(Kind::Special);
    }
    names_document(path).then_some(Kind::Document)
}

#[cfg(unix)]
fn is_special(file_type: &std::fs::FileType) -> bool {
    use std::os::unix::fs::FileTypeExt as _;
    file_type.is_fifo()
        || file_type.is_char_device()
        || file_type.is_block_device()
        || file_type.is_socket()
}

#[cfg(not(unix))]
fn is_special(_file_type: &std::fs::FileType) -> bool {
    false
}

#[cfg(unix)]
fn identity(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt as _;
    meta.ino()
}

#[cfg(not(unix))]
fn identity(_meta: &std::fs::Metadata) -> u64 {
    0
}

/// Whether the last part of `path` names a Signex document: an extension
/// starting with `snx`, in any case, trailing dots and spaces and an NTFS
/// stream taken off (the sandbox's own reading).
fn names_document(path: &Path) -> bool {
    let Some(name) = path.file_name().map(|name| name.to_string_lossy()) else {
        return false;
    };
    let name = name.trim_end_matches(['.', ' ']);
    let name = name.split(':').next().unwrap_or(name);
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.to_ascii_lowercase().starts_with("snx"))
}

/// The notebook files the app owns now: the main notebook and every file
/// it includes, read from disk as they are at sweep time (a chapter the
/// app made while the cell ran is included by then), through no link.
pub(crate) fn notebook_files(project: &Path) -> Vec<PathBuf> {
    let folder = project.join(NOTEBOOK_DIR);
    let read = |path: &str| {
        let file = folder.join(path);
        if is_link(&file) {
            return Err(std::io::Error::other("a link"));
        }
        std::fs::read(file)
    };
    let (sources, _) = signex_notebook::NotebookSources::load(DEFAULT_NOTEBOOK_FILE, read);
    std::iter::once(folder.join(DEFAULT_NOTEBOOK_FILE))
        .chain(sources.paths().map(|path| folder.join(path)))
        .collect()
}

/// After the run `run` (a name unique to it, a folder name): remove the
/// links, FIFOs, devices and sockets it made, move the Signex documents
/// that appeared into the quarantine folder, and say so; name a Signex
/// document changed in place or gone. The main notebook and `protected`
/// (files the app owns: open, saving, included; links resolved) are never
/// moved, nor named as changed or gone, since the app may save them while
/// the cell runs. `baseline` is the cell folders' bytes when the run's
/// first cell started. `None` when the run left nothing of the kind.
pub(crate) fn sweep(
    project: &Path,
    before: &Snapshot,
    baseline: u64,
    run: &str,
    protected: &[PathBuf],
) -> Option<WorkerProblem> {
    let after = look(project);
    let main = project.join(NOTEBOOK_DIR).join(DEFAULT_NOTEBOOK_FILE);
    let is_protected = |path: &Path| {
        path == main
            || protected.iter().any(|kept| kept == path)
            || std::fs::canonicalize(path).is_ok_and(|real| protected.contains(&real))
    };
    let (mut removed, mut moved, mut kept, mut changed) = (vec![], vec![], vec![], vec![]);
    // A document gone after the run (removed, or renamed by native code).
    let gone: Vec<String> = before
        .marks
        .iter()
        .filter(|(path, mark)| {
            mark.kind == Kind::Document && !after.marks.contains_key(*path) && !is_protected(path)
        })
        .map(|(path, _)| path.display().to_string())
        .collect();
    for (path, mark) in &after.marks {
        match before.marks.get(path) {
            Some(was) if was != mark && mark.kind == Kind::Document => {
                if !is_protected(path) {
                    changed.push(path.display().to_string());
                }
            }
            Some(_) => {}
            None if mark.kind == Kind::Document => {
                if is_protected(path) {
                    continue;
                }
                match quarantine(project, run, path) {
                    Ok(to) => moved.push(MovedFile {
                        from: path.display().to_string(),
                        to: to.display().to_string(),
                    }),
                    Err(_) => kept.push(path.display().to_string()),
                }
            }
            None => {
                // Gone already is fine; one that will not go is named too.
                let _removed = std::fs::remove_file(path);
                removed.push(path.display().to_string());
            }
        }
    }
    if !(removed.is_empty() && moved.is_empty() && kept.is_empty()) {
        return Some(WorkerProblem::Planted {
            removed,
            moved,
            kept,
        });
    }
    if !(changed.is_empty() && gone.is_empty()) {
        return Some(WorkerProblem::DocumentChanged {
            changed,
            removed: gone,
        });
    }
    over_quota(baseline, &after)
}

/// Move `path` (a file or folder under `project`) to
/// `<QUARANTINE>/<run>/<its path in the project>`, the folders made one
/// real folder at a time and nothing replaced; its new place.
fn quarantine(project: &Path, run: &str, path: &Path) -> std::io::Result<PathBuf> {
    let relative = path
        .strip_prefix(project)
        .map_err(|_| std::io::Error::other("not inside the project"))?;
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let (name, folders) = parts
        .split_last()
        .ok_or_else(|| std::io::Error::other("no name"))?;
    let mut folder = format!("{QUARANTINE}/{run}");
    for part in folders {
        folder.push('/');
        folder.push_str(part);
    }
    let target = make_real_folder(project, &folder)?.join(name);
    if std::fs::symlink_metadata(&target).is_ok() {
        return Err(std::io::Error::other("already there"));
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

/// The run's folders grew past their quota (or could not be counted).
pub(crate) fn over_quota(baseline: u64, now: &Snapshot) -> Option<WorkerProblem> {
    let grown = now.bytes.saturating_sub(baseline);
    (now.cut || grown > CellLimits::WRITE_GROWTH_BYTES).then_some(WorkerProblem::OverQuota {
        mib: CellLimits::WRITE_GROWTH_BYTES >> 20,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("notebook/attachments")).unwrap();
        std::fs::create_dir_all(dir.path().join(".signex/cells")).unwrap();
        std::fs::write(dir.path().join("notebook/design.snxnbk"), "= Notes\n").unwrap();
        dir
    }

    fn swept(dir: &tempfile::TempDir, before: &Snapshot) -> Option<WorkerProblem> {
        sweep(dir.path(), before, before.bytes, "run-7", &[])
    }

    #[test]
    fn a_run_that_left_nothing_new_passes() {
        let dir = project();
        let before = look(dir.path());
        std::fs::write(dir.path().join("notebook/ripple.csv"), "t,v\n").unwrap();
        assert_eq!(swept(&dir, &before), None);
        assert!(dir.path().join("notebook/design.snxnbk").exists(), "kept");
    }

    /// The person may make a chapter while a cell runs: a new Signex
    /// document is moved to the run's quarantine, never deleted, and named
    /// with its new place; it reads there as it was.
    #[test]
    fn a_new_signex_document_is_moved_to_the_quarantine_not_deleted() {
        let dir = project();
        let before = look(dir.path());
        let chapter = dir.path().join("notebook/chapters/power.snxnbk");
        std::fs::create_dir_all(chapter.parent().unwrap()).unwrap();
        std::fs::write(&chapter, "= Power stage\n").unwrap();
        let odd = dir.path().join("notebook/attachments/board.SNXSCH.");
        std::fs::write(&odd, "x").unwrap();
        let problem = swept(&dir, &before);
        let Some(WorkerProblem::Planted {
            removed,
            moved,
            kept,
        }) = &problem
        else {
            panic!("not named: {problem:?}");
        };
        assert!(removed.is_empty() && kept.is_empty(), "{problem:?}");
        assert_eq!(moved.len(), 2, "{problem:?}");
        let quarantined = dir
            .path()
            .join(".signex/quarantine/run-7/notebook/chapters/power.snxnbk");
        assert!(!chapter.exists(), "moved out of the way");
        assert_eq!(
            std::fs::read_to_string(&quarantined).unwrap(),
            "= Power stage\n",
            "still readable at its new place"
        );
        assert!(
            moved
                .iter()
                .any(|file| file.from == chapter.display().to_string()
                    && Path::new(&file.to)
                        .ends_with("quarantine/run-7/notebook/chapters/power.snxnbk"))
        );
        assert!(dir.path().join("notebook/design.snxnbk").exists());
        // Review 3, M1/M2: the quarantine is outside every folder a cell
        // may write, so no later cell changes it.
        for root in CELL_WRITE_FOLDERS {
            assert!(!quarantined.starts_with(dir.path().join(root)), "{root}");
        }
        // The next run starts from the folders as they are now.
        assert_eq!(swept(&dir, &look(dir.path())), None);
    }

    /// Review 3, M1: a Signex document gone after the run (removed, or
    /// renamed by native code) is named.
    #[test]
    fn a_signex_document_gone_after_the_run_is_named() {
        let dir = project();
        let chapter = dir.path().join("notebook/power.snxnbk");
        std::fs::write(&chapter, "= Power\n").unwrap();
        let before = look(dir.path());
        std::fs::remove_file(&chapter).unwrap();
        let problem = swept(&dir, &before);
        assert!(
            matches!(&problem, Some(WorkerProblem::DocumentChanged { changed, removed })
                if changed.is_empty() && removed == &[chapter.display().to_string()]),
            "{problem:?}"
        );
    }

    /// Review 3, M2: every byte under the write roots counts, and the
    /// quota is the run's: it counts from the run's first cell.
    #[test]
    fn every_byte_counts_against_the_runs_quota() {
        let dir = project();
        let first = look(dir.path());
        let deep = dir.path().join(".signex/cells/quarantine/a");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("f0"), vec![0_u8; 4096]).unwrap();
        let now = look(dir.path());
        assert_eq!(now.bytes, first.bytes + 4096, "no folder is skipped");
        // A later cell of the same run measures from the run's start.
        let later_cell = now.clone();
        assert!(sweep(dir.path(), &later_cell, first.bytes, "run-9", &[]).is_none());
        let past = Snapshot {
            bytes: first.bytes + CellLimits::WRITE_GROWTH_BYTES + 1,
            ..Snapshot::default()
        };
        assert!(over_quota(first.bytes, &past).is_some());
    }

    /// Review 3, minor 2: the files the main notebook includes at sweep
    /// time are the app's, a chapter made during the run included.
    #[test]
    fn the_notebook_files_are_read_at_sweep_time() {
        let dir = project();
        std::fs::write(
            dir.path().join("notebook/design.snxnbk"),
            "= Notes\n#include \"chapters/power.snxnbk\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("notebook/chapters")).unwrap();
        std::fs::write(dir.path().join("notebook/chapters/power.snxnbk"), "= P\n").unwrap();
        let files = notebook_files(dir.path());
        assert!(files.contains(&dir.path().join("notebook/design.snxnbk")));
        assert!(
            files.contains(&dir.path().join("notebook/chapters/power.snxnbk")),
            "{files:?}"
        );
    }

    /// The main notebook and the files the app has open are never moved,
    /// even when they appeared during the run.
    #[test]
    fn the_main_notebook_and_the_apps_open_files_are_never_moved() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("notebook")).unwrap();
        let before = look(dir.path());
        let main = dir.path().join("notebook/design.snxnbk");
        let open = dir.path().join("notebook/chapter.snxnbk");
        std::fs::write(&main, "= New\n").unwrap();
        std::fs::write(&open, "= Open in a tab\n").unwrap();
        assert_eq!(
            sweep(dir.path(), &before, before.bytes, "run-8", &[open.clone()]),
            None
        );
        assert!(main.exists() && open.exists());
    }

    #[test]
    fn a_signex_document_changed_in_place_is_named() {
        let dir = project();
        let sheet = dir.path().join("notebook/attachments/board.snxsch");
        std::fs::write(&sheet, "sheet\n").unwrap();
        let before = look(dir.path());
        std::fs::write(&sheet, "sheet changed by a cell\n").unwrap();
        assert!(matches!(
            swept(&dir, &before),
            Some(WorkerProblem::DocumentChanged { changed, .. }) if changed.len() == 1
        ));
        assert!(sheet.exists(), "named, not moved");
    }

    /// Review 3, minor 1: the person's own save of the main notebook or an
    /// open file during the run is not named as a cell's change.
    #[test]
    fn the_apps_own_save_during_the_run_is_not_named() {
        let dir = project();
        let open = dir.path().join("notebook/chapter.snxnbk");
        std::fs::write(&open, "= Chapter\n").unwrap();
        let before = look(dir.path());
        std::fs::write(dir.path().join("notebook/design.snxnbk"), "= Saved\n").unwrap();
        std::fs::write(&open, "= Chapter, saved\n").unwrap();
        assert_eq!(
            sweep(dir.path(), &before, before.bytes, "run-10", &[open.clone()]),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_new_link_or_fifo_is_removed_and_fails_the_cell() {
        let dir = project();
        let before = look(dir.path());
        let link = dir.path().join("notebook/k.png");
        std::os::unix::fs::symlink("/etc/passwd", &link).unwrap();
        let fifo = dir.path().join(".signex/cells/pipe");
        let name = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
        // SAFETY: mkfifo reads the NUL-terminated path it is handed.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let problem = swept(&dir, &before);
        assert!(
            matches!(&problem, Some(WorkerProblem::Planted { removed, moved, .. })
                if removed.len() == 2 && moved.is_empty()),
            "{problem:?}"
        );
        assert!(std::fs::symlink_metadata(&link).is_err());
        assert!(std::fs::symlink_metadata(&fifo).is_err());
    }

    /// Minor 9: the folders may grow by the quota and no more.
    #[test]
    fn the_folders_may_grow_by_their_quota_only() {
        let within = Snapshot {
            bytes: 10 + CellLimits::WRITE_GROWTH_BYTES,
            ..Snapshot::default()
        };
        assert_eq!(over_quota(10, &within), None);
        let past = Snapshot {
            bytes: 11 + CellLimits::WRITE_GROWTH_BYTES,
            ..Snapshot::default()
        };
        assert!(over_quota(10, &past).is_some());
        let cut = Snapshot {
            cut: true,
            ..Snapshot::default()
        };
        assert!(over_quota(10, &cut).is_some(), "uncounted is over");
    }
}
