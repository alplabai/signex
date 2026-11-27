//! What a run left in the folders a cell may write (`notebook/` and
//! `.signex/cells/`), looked at without following a link: before the run,
//! while it runs and after it (security review 2, major 2 and minors 4
//! and 9). The hook refuses a Signex document, a link, a FIFO or a device
//! there, but native code inside a cell passes the hook; this is the check
//! that does not depend on it. A new one is removed and fails the cell; a
//! Signex document changed in place fails it and is named; the folders may
//! grow by [`CellLimits::WRITE_GROWTH_BYTES`] at most.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_notebook::cell::{CELL_WRITE_FOLDERS, WorkerProblem};

use crate::CellLimits;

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

/// After a run: remove what it made that a cell may not make, and say so;
/// name a Signex document it changed in place. `None` when it left
/// nothing of the kind.
pub(crate) fn sweep(project: &Path, before: &Snapshot) -> Option<WorkerProblem> {
    let after = look(project);
    let mut planted = Vec::new();
    let mut changed = Vec::new();
    for (path, mark) in &after.marks {
        match before.marks.get(path) {
            None => {
                remove(path, mark.kind);
                planted.push(path.display().to_string());
            }
            Some(was) if was != mark => changed.push(path.display().to_string()),
            Some(_) => {}
        }
    }
    if !planted.is_empty() {
        return Some(WorkerProblem::Planted { paths: planted });
    }
    if !changed.is_empty() {
        return Some(WorkerProblem::DocumentChanged { paths: changed });
    }
    over_quota(before, &after)
}

/// The run's folders grew past their quota (or could not be counted).
pub(crate) fn over_quota(before: &Snapshot, now: &Snapshot) -> Option<WorkerProblem> {
    let grown = now.bytes.saturating_sub(before.bytes);
    (now.cut || grown > CellLimits::WRITE_GROWTH_BYTES).then_some(WorkerProblem::OverQuota {
        mib: CellLimits::WRITE_GROWTH_BYTES >> 20,
    })
}

fn remove(path: &Path, kind: Kind) {
    let is_folder = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir());
    // Gone already is fine; a removal that fails leaves the cell failed and
    // the entry named all the same.
    let _removed = if kind == Kind::Document && is_folder {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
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

    #[test]
    fn a_run_that_left_nothing_new_passes() {
        let dir = project();
        let before = look(dir.path());
        std::fs::write(dir.path().join("notebook/ripple.csv"), "t,v\n").unwrap();
        assert_eq!(sweep(dir.path(), &before), None);
        assert!(dir.path().join("notebook/design.snxnbk").exists(), "kept");
    }

    #[test]
    fn a_new_signex_document_is_removed_and_fails_the_cell() {
        let dir = project();
        let before = look(dir.path());
        let planted = dir.path().join("notebook/attachments/board.SNXSCH.");
        std::fs::write(&planted, "x").unwrap();
        let problem = sweep(dir.path(), &before);
        assert!(
            matches!(&problem, Some(WorkerProblem::Planted { paths }) if paths.len() == 1),
            "{problem:?}"
        );
        assert!(!planted.exists(), "removed");
        assert!(dir.path().join("notebook/design.snxnbk").exists());
    }

    #[test]
    fn a_signex_document_changed_in_place_is_named() {
        let dir = project();
        let before = look(dir.path());
        std::fs::write(
            dir.path().join("notebook/design.snxnbk"),
            "= Changed by a cell\n",
        )
        .unwrap();
        assert!(matches!(
            sweep(dir.path(), &before),
            Some(WorkerProblem::DocumentChanged { .. })
        ));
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
        let problem = sweep(dir.path(), &before);
        assert!(
            matches!(&problem, Some(WorkerProblem::Planted { paths }) if paths.len() == 2),
            "{problem:?}"
        );
        assert!(std::fs::symlink_metadata(&link).is_err());
        assert!(std::fs::symlink_metadata(&fifo).is_err());
    }

    /// Minor 9: the folders may grow by the quota and no more.
    #[test]
    fn the_folders_may_grow_by_their_quota_only() {
        let before = Snapshot {
            bytes: 10,
            ..Snapshot::default()
        };
        let within = Snapshot {
            bytes: 10 + CellLimits::WRITE_GROWTH_BYTES,
            ..Snapshot::default()
        };
        assert_eq!(over_quota(&before, &within), None);
        let past = Snapshot {
            bytes: 11 + CellLimits::WRITE_GROWTH_BYTES,
            ..Snapshot::default()
        };
        assert!(over_quota(&before, &past).is_some());
        let cut = Snapshot {
            cut: true,
            ..Snapshot::default()
        };
        assert!(over_quota(&before, &cut).is_some(), "uncounted is over");
    }
}
