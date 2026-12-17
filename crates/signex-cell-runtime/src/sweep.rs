//! What a run left in the folders a cell may write (`notebook/cell-output/`
//! and `.signex/cells/`; the rest of `notebook/` is read only to cells,
//! Caner, 2026-11-28), looked at without following a link: before the run,
//! while it runs and after it (security review 2, major 2 and minors 4
//! and 9). The hook refuses a Signex document, a link, a FIFO or a device
//! there, but native code inside a cell passes the hook; this is the check
//! that does not depend on it. A new link, FIFO, device or socket (never
//! the person's data) is removed; a new Signex document is never deleted,
//! since the person may have made it while the cell ran (a copy from the
//! file manager): it is moved into the run's
//! quarantine folder and named with its new place. Either fails the cell.
//! The main notebook and every file the app has open are never touched; a
//! Signex document changed in place or gone is named, not moved. All the
//! cell folders' bytes count, and a run (every cell of it) is stopped once
//! it has grown them past [`CellLimits::WRITE_GROWTH_BYTES`] (counted about
//! every half second while a cell runs, and after; what was written before
//! the count saw it stays). A folder the walk cannot list stops it too.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_notebook::cell::{
    CELL_OUTPUT_DIR, CELL_WRITE_FOLDERS, MovedFile, WorkerProblem, names_signex_document,
};
use signex_notebook::{DEFAULT_NOTEBOOK_FILE, NOTEBOOK_DIR};

use crate::CellLimits;
use crate::folders::{is_link, link_count, make_real_folder, project_path};
use crate::helpers::is_packed_python;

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

/// The most the quarantine may hold, all runs together; a document past it
/// is left where it is and named (review 4, minor 3).
pub const QUARANTINE_BYTES: u64 = 1 << 30;

/// The cell folders as a run found them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    marks: BTreeMap<PathBuf, Mark>,
    /// The bytes of every regular file under the write folders and the
    /// quarantine: a document moved to the quarantine still counts.
    pub(crate) bytes: u64,
    /// The quarantine's share of [`Self::bytes`].
    pub(crate) quarantine_bytes: u64,
    /// The folder the walk was in when it stopped at [`MAX_ENTRIES`].
    pub(crate) cut: Option<PathBuf>,
    /// The first file under the write folders with another name (a hard
    /// link): the run is refused before, and fails after (review of the
    /// 2026-11-28 rulings, M1).
    pub(crate) hard_linked: Option<PathBuf>,
    /// Compiled or packed Python under `notebook/cell-output/` (review of
    /// the 2026-11-28 rulings, minor 2): a new one fails the run that
    /// wrote it, named, since no later run starts while it is there.
    pub(crate) packed: std::collections::BTreeSet<PathBuf>,
    /// The first folder or entry under the write folders or the quarantine
    /// the walk could not list or read (one gone meanwhile is not): what
    /// is in it is not counted, so the run is stopped (review of PR #3276,
    /// major 1: fail closed).
    pub(crate) unlisted: Option<PathBuf>,
}

/// The cell folders of `project` now, and the quarantine's bytes.
pub(crate) fn look(project: &Path) -> Snapshot {
    look_capped(project, MAX_ENTRIES, &mut 0)
}

/// [`look`] with the entry cap given; `peak` takes the most entries the
/// walk held, listed but not yet handled, across its levels at once.
fn look_capped(project: &Path, cap: usize, peak: &mut usize) -> Snapshot {
    let mut snapshot = Snapshot::default();
    let mut seen = 0usize;
    // Each root one part at a time: the paths the sweep names carry the
    // platform's own separators throughout.
    let output = project_path(project, CELL_OUTPUT_DIR);
    for folder in CELL_WRITE_FOLDERS {
        // Past the cut nothing more is handled, the later roots included.
        if snapshot.cut.is_some() {
            break;
        }
        let mut walk = Walk {
            snapshot: &mut snapshot,
            seen: &mut seen,
            cap,
            peak: &mut *peak,
            disk: &RealDisk,
            mark: true,
            output: output.clone(),
        };
        walk.folder(&project_path(project, folder), false);
    }
    if snapshot.cut.is_some() {
        return snapshot;
    }
    let before = snapshot.bytes;
    let mut walk = Walk {
        snapshot: &mut snapshot,
        seen: &mut seen,
        cap,
        peak,
        disk: &RealDisk,
        mark: false,
        output,
    };
    walk.folder(&project_path(project, QUARANTINE), false);
    snapshot.quarantine_bytes = snapshot.bytes.saturating_sub(before);
    snapshot
}

/// One walk: every entry under a folder, none skipped, inside a Signex
/// document's folder too (review 4, major 3).
struct Walk<'a> {
    snapshot: &'a mut Snapshot,
    /// The entries read so far, handled or still waiting in a level.
    seen: &'a mut usize,
    /// The most entries the walk reads, [`MAX_ENTRIES`] outside tests.
    cap: usize,
    /// The most entries held in the levels at once.
    peak: &'a mut usize,
    /// The file system the walk lists and looks at.
    disk: &'a dyn Disk,
    /// Whether entries are marked (the write folders) or only counted
    /// (the quarantine).
    mark: bool,
    /// `notebook/cell-output/` of the project.
    output: PathBuf,
}

impl Walk<'_> {
    /// Note `path` as not listed or read, unless it is simply not there
    /// (removed meanwhile, or a folder not made yet).
    fn unlisted(&mut self, path: &Path, error: &std::io::Error) {
        if error.kind() != std::io::ErrorKind::NotFound {
            self.snapshot
                .unlisted
                .get_or_insert_with(|| path.to_path_buf());
        }
    }

    /// Walk `root` and everything under it, a folder's entries in listing
    /// order, each subfolder before the next entry. A level waits as the
    /// entries it has left, not as an open handle, so a tree thousands of
    /// levels deep (a cell can make one) holds no handle and no stack
    /// frame per level.
    fn folder(&mut self, root: &Path, in_document: bool) {
        let disk = self.disk;
        let mut levels: Vec<Level> = Vec::new();
        let mut held = 0usize;
        let mut next = Some((root.to_path_buf(), in_document));
        loop {
            if let Some((opened, in_document)) = next.take() {
                let dir = opened.as_path();
                let Some(entries) = disk.listed(dir, self) else {
                    continue;
                };
                // Each entry counts as it is read into a level; a listing
                // that would pass the cap is not kept, and cuts the walk.
                let room = self.cap.saturating_sub(*self.seen).saturating_add(1);
                let entries = entries.take(room).collect::<Vec<_>>();
                if *self.seen + entries.len() > self.cap {
                    self.snapshot.cut.get_or_insert_with(|| dir.to_path_buf());
                    return;
                }
                *self.seen += entries.len();
                held += entries.len();
                *self.peak = (*self.peak).max(held);
                let entries = entries.into_iter();
                levels.push(Level {
                    dir: opened,
                    in_document,
                    entries,
                });
            }
            let Some(level) = levels.last_mut() else {
                return;
            };
            let Some(entry) = level.entries.next() else {
                levels.pop();
                continue;
            };
            held -= 1;
            let dir = level.dir.as_path();
            let in_document = level.in_document;
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    self.unlisted(dir, &error);
                    continue;
                }
            };
            let Some((path, meta)) = disk.stated(&entry, self) else {
                continue;
            };
            let kind = kind_of(&path, &meta, in_document);
            if meta.is_file() {
                self.snapshot.bytes = self.snapshot.bytes.saturating_add(meta.len());
            }
            if self.mark
                && path.starts_with(&self.output)
                && is_packed_python(&entry.file_name().to_string_lossy())
            {
                self.snapshot.packed.insert(path.clone());
            }
            if self.mark && !meta.is_dir() && link_count(&meta) > 1 {
                self.snapshot
                    .hard_linked
                    .get_or_insert_with(|| path.clone());
            }
            if let Some(kind) = kind.filter(|_| self.mark) {
                // A folder changes as files come and go in it; its files
                // are marked each, so only its being there is.
                let file = !meta.is_dir();
                let mark = Mark {
                    kind,
                    len: if file { meta.len() } else { 0 },
                    modified: meta.modified().ok().filter(|_| file),
                    identity: identity(&meta),
                };
                self.snapshot.marks.insert(path.clone(), mark);
            }
            if meta.is_dir() {
                next = Some((path, kind == Some(Kind::Document)));
            }
        }
    }
}

/// A folder the walk is part way through: what is left of its listing.
struct Level {
    dir: PathBuf,
    in_document: bool,
    entries: std::vec::IntoIter<std::io::Result<std::fs::DirEntry>>,
}

fn kind_of(path: &Path, meta: &std::fs::Metadata, in_document: bool) -> Option<Kind> {
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        return Some(Kind::Link);
    }
    if is_special(&file_type) {
        return Some(Kind::Special);
    }
    (in_document || names_document(path)).then_some(Kind::Document)
}

/// Whether `size` more bytes fit a quarantine holding `quarantined`.
fn fits_quarantine(quarantined: u64, size: u64) -> bool {
    quarantined.saturating_add(size) <= QUARANTINE_BYTES
}

/// The bytes of the regular files under `path` (a file or a folder),
/// through no link.
///
/// A tree of more than [`MAX_ENTRIES`] entries is not counted to its end:
/// it counts as too big for any quarantine (`u64::MAX`), so it is left in
/// place and named.
fn tree_bytes(top: &Path) -> u64 {
    tree_bytes_capped(top, MAX_ENTRIES, &mut 0)
}

/// [`tree_bytes`] with the entry cap given; `peak` takes the most entries
/// held, listed but not yet looked at, across the levels at once. Walked
/// as [`Walk::folder`] is: no call, handle or list of the whole tree per
/// level, each listing taken only as far as the cap leaves room.
fn tree_bytes_capped(top: &Path, cap: usize, peak: &mut usize) -> u64 {
    let disk: &dyn Disk = &RealDisk;
    let mut total = 0_u64;
    let (mut seen, mut held) = (0usize, 0usize);
    let mut levels: Vec<std::vec::IntoIter<PathBuf>> = Vec::new();
    let mut next = Some(top.to_path_buf());
    loop {
        if let Some(path) = next.take() {
            let room = cap.saturating_sub(seen).saturating_add(1);
            match disk.node(&path, room) {
                Node::Bytes(bytes) => total = total.saturating_add(bytes),
                Node::Folder(listing) => {
                    if seen + listing.len() > cap {
                        return u64::MAX;
                    }
                    seen += listing.len();
                    held += listing.len();
                    *peak = (*peak).max(held);
                    levels.push(listing.into_iter());
                }
            }
        }
        let Some(level) = levels.last_mut() else {
            return total;
        };
        let Some(entry) = level.next() else {
            levels.pop();
            continue;
        };
        held -= 1;
        next = Some(entry);
    }
}

/// What one path counts as in a tree's bytes.
enum Node {
    /// A file's bytes; nothing for what is neither a file nor a folder.
    Bytes(u64),
    /// A folder's entries, the first `room` of them.
    Folder(Vec<PathBuf>),
}

/// The sweep's file access, reached through this trait (a generic or `dyn`
/// call) so it has one place.
trait Disk {
    /// The entries of `dir`; `None`, noted on `walk`, when it cannot be
    /// listed.
    fn listed(&self, dir: &Path, walk: &mut Walk<'_>) -> Option<std::fs::ReadDir>;

    /// The path of `entry` and its own metadata, through no link; `None`,
    /// noted on `walk`, when it cannot be read.
    fn stated(
        &self,
        entry: &std::fs::DirEntry,
        walk: &mut Walk<'_>,
    ) -> Option<(PathBuf, std::fs::Metadata)>;

    /// `path` as a tree counts it, through no link.
    fn node(&self, path: &Path, room: usize) -> Node;
}

/// The real file system.
struct RealDisk;

impl Disk for RealDisk {
    fn listed(&self, dir: &Path, walk: &mut Walk<'_>) -> Option<std::fs::ReadDir> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                walk.unlisted(dir, &error);
                return None;
            }
        };
        Some(entries)
    }

    fn stated(
        &self,
        entry: &std::fs::DirEntry,
        walk: &mut Walk<'_>,
    ) -> Option<(PathBuf, std::fs::Metadata)> {
        let path = entry.path();
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) => {
                walk.unlisted(&path, &error);
                return None;
            }
        };
        Some((path, meta))
    }

    fn node(&self, path: &Path, room: usize) -> Node {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return Node::Bytes(0);
        };
        if meta.is_file() {
            return Node::Bytes(meta.len());
        }
        if !meta.is_dir() {
            return Node::Bytes(0);
        }
        Node::Folder(
            std::fs::read_dir(path)
                .map(|entries| {
                    entries
                        .flatten()
                        .take(room)
                        .map(|entry| entry.path())
                        .collect()
                })
                .unwrap_or_default(),
        )
    }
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
    path.file_name()
        .is_some_and(|name| names_signex_document(&name.to_string_lossy()))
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
    let mut gone: Vec<String> = before
        .marks
        .iter()
        .filter(|(path, mark)| {
            mark.kind == Kind::Document && !after.marks.contains_key(*path) && !is_protected(path)
        })
        .map(|(path, _)| path.display().to_string())
        .collect();
    // Paths come parent first: what is inside a folder already moved went
    // with it.
    let mut moved_folders: Vec<PathBuf> = Vec::new();
    let mut quarantined = after.quarantine_bytes;
    for (path, mark) in &after.marks {
        if moved_folders.iter().any(|folder| path.starts_with(folder)) {
            continue;
        }
        match before.marks.get(path) {
            // A document replaced by a link, a FIFO or a device at the same
            // path: the stand-in goes, the document is gone (minor 8).
            Some(was) if was.kind == Kind::Document && mark.kind != Kind::Document => {
                let _removed = std::fs::remove_file(path);
                removed.push(path.display().to_string());
                if !is_protected(path) {
                    gone.push(path.display().to_string());
                }
            }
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
                let size = tree_bytes(path);
                let fits = fits_quarantine(quarantined, size);
                match fits.then(|| quarantine(project, run, path)) {
                    Some(Ok(to)) => {
                        quarantined = quarantined.saturating_add(size);
                        moved_folders.push(path.clone());
                        moved.push(MovedFile {
                            from: path.display().to_string(),
                            to: to.display().to_string(),
                        });
                    }
                    Some(Err(_)) | None => kept.push(path.display().to_string()),
                }
            }
            None => {
                // Gone already is fine; one that will not go is named too.
                let _removed = std::fs::remove_file(path);
                removed.push(path.display().to_string());
            }
        }
    }
    // Every list in one answer, so a planted file does not hide a document
    // changed or removed (minor 1).
    let any = [&removed, &kept, &changed, &gone]
        .iter()
        .any(|list| !list.is_empty())
        || !moved.is_empty();
    if any {
        return Some(WorkerProblem::Planted {
            removed,
            moved,
            kept,
            changed,
            gone,
        });
    }
    // Compiled or packed Python the cell wrote into notebook/cell-output/:
    // no later run starts while it is there, so this run fails and names
    // it (review of the 2026-11-28 rulings, minor 2).
    if let Some(path) = after
        .packed
        .iter()
        .find(|path| !before.packed.contains(*path))
    {
        return Some(WorkerProblem::PackedFileWritten {
            path: path.display().to_string(),
        });
    }
    // A hard link under a write folder after the run: no cell makes one
    // (no link call in the seccomp allow-list, `os.link` refused by the
    // hook), so this is a last check; it fails the cell, and the next run
    // is refused until it is gone.
    if let Some(path) = &after.hard_linked {
        return Some(WorkerProblem::HardLinkedFile {
            path: path.display().to_string(),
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
    // Bytes in a folder the walk cannot list are not counted: the run is
    // stopped, naming it (review of PR #3276, major 1).
    if let Some(path) = &now.unlisted {
        return Some(WorkerProblem::FolderNotListed {
            path: path.display().to_string(),
        });
    }
    if let Some(folder) = &now.cut {
        return Some(WorkerProblem::TooManyEntries {
            folder: folder.display().to_string(),
            limit: MAX_ENTRIES as u64,
        });
    }
    let grown = now.bytes.saturating_sub(baseline);
    (grown > CellLimits::WRITE_GROWTH_BYTES).then_some(WorkerProblem::OverQuota {
        mib: CellLimits::WRITE_GROWTH_BYTES >> 20,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("notebook/cell-output/attachments")).unwrap();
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
        std::fs::write(dir.path().join("notebook/cell-output/ripple.csv"), "t,v\n").unwrap();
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
        let chapter = dir
            .path()
            .join("notebook/cell-output/chapters/power.snxnbk");
        std::fs::create_dir_all(chapter.parent().unwrap()).unwrap();
        std::fs::write(&chapter, "= Power stage\n").unwrap();
        let odd = dir
            .path()
            .join("notebook/cell-output/attachments/board.SNXSCH.");
        std::fs::write(&odd, "x").unwrap();
        let problem = swept(&dir, &before);
        let Some(WorkerProblem::Planted {
            removed,
            moved,
            kept,
            ..
        }) = &problem
        else {
            panic!("not named: {problem:?}");
        };
        assert!(removed.is_empty() && kept.is_empty(), "{problem:?}");
        assert_eq!(moved.len(), 2, "{problem:?}");
        let quarantined = dir
            .path()
            .join(".signex/quarantine/run-7/notebook/cell-output/chapters/power.snxnbk");
        assert!(!chapter.exists(), "moved out of the way");
        assert_eq!(
            std::fs::read_to_string(&quarantined).unwrap(),
            "= Power stage\n",
            "still readable at its new place"
        );
        // Compared as paths: the separators are the platform's.
        assert!(moved.iter().any(|file| {
            Path::new(&file.from) == chapter
                && Path::new(&file.to)
                    .ends_with("quarantine/run-7/notebook/cell-output/chapters/power.snxnbk")
        }));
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
        let chapter = dir.path().join("notebook/cell-output/power.snxnbk");
        std::fs::write(&chapter, "= Power\n").unwrap();
        let before = look(dir.path());
        std::fs::remove_file(&chapter).unwrap();
        let problem = swept(&dir, &before);
        // Compared as paths (the separators are the platform's), and the
        // path named has one kind of separator throughout.
        assert!(
            matches!(&problem, Some(WorkerProblem::Planted { changed, gone, .. })
                if changed.is_empty()
                    && gone.len() == 1
                    && Path::new(&gone[0]) == chapter
                    && gone[0] == project_path(dir.path(), "notebook/cell-output/power.snxnbk")
                        .display()
                        .to_string()),
            "{problem:?}"
        );
    }

    /// Review of PR #3276 (Windows): a path built from a `/`-separated
    /// relative one has the platform's separators throughout.
    #[test]
    fn a_project_path_has_one_kind_of_separator() {
        let root = Path::new("project");
        let built = project_path(root, "notebook/cell-output/x.csv");
        assert_eq!(
            built,
            root.join("notebook").join("cell-output").join("x.csv")
        );
        assert_eq!(
            built.display().to_string(),
            root.join("notebook")
                .join("cell-output")
                .join("x.csv")
                .display()
                .to_string()
        );
        assert_eq!(project_path(root, "a//b/"), root.join("a").join("b"));
    }

    /// Review 4, minor 1: a planted file does not hide a document changed
    /// or gone in the same run: one answer names all.
    #[cfg(unix)]
    #[test]
    fn every_finding_of_a_run_is_named_together() {
        let dir = project();
        let sheet = dir.path().join("notebook/cell-output/board.snxsch");
        let chapter = dir.path().join("notebook/cell-output/power.snxnbk");
        std::fs::write(&sheet, "sheet\n").unwrap();
        std::fs::write(&chapter, "= Power\n").unwrap();
        let before = look(dir.path());
        std::fs::write(&sheet, "sheet, changed\n").unwrap();
        std::fs::remove_file(&chapter).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", dir.path().join("notebook/cell-output/k.png"))
            .unwrap();
        let problem = swept(&dir, &before);
        assert!(
            matches!(&problem, Some(WorkerProblem::Planted { removed, changed, gone, .. })
                if removed.len() == 1 && changed.len() == 1 && gone.len() == 1),
            "{problem:?}"
        );
    }

    /// Review 4, minor 8: a document replaced by a link at its path: the
    /// link goes and the document is named gone.
    #[cfg(unix)]
    #[test]
    fn a_document_replaced_by_a_link_is_named_gone() {
        let dir = project();
        let sheet = dir.path().join("notebook/cell-output/board.snxsch");
        std::fs::write(&sheet, "sheet\n").unwrap();
        let before = look(dir.path());
        std::fs::remove_file(&sheet).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", &sheet).unwrap();
        let problem = swept(&dir, &before);
        assert!(
            matches!(&problem, Some(WorkerProblem::Planted { removed, gone, .. })
                if removed.len() == 1 && gone.len() == 1),
            "{problem:?}"
        );
        assert!(std::fs::symlink_metadata(&sheet).is_err(), "the link went");
    }

    /// Review 4, major 3: a folder named `*.snx*` is walked: its bytes
    /// count and a file made in it is the document's, moved to the
    /// quarantine; a new such folder moves whole.
    #[test]
    fn inside_a_document_folder_is_walked_and_counted() {
        let dir = project();
        let library = dir.path().join("notebook/cell-output/parts.snxlib");
        std::fs::create_dir_all(&library).unwrap();
        std::fs::write(library.join("r.sym"), "symbol\n").unwrap();
        let before = look(dir.path());
        std::fs::write(library.join("f0"), vec![0_u8; 4096]).unwrap();
        let shipped = dir.path().join("notebook/cell-output/c.snxq");
        std::fs::create_dir_all(&shipped).unwrap();
        std::fs::write(shipped.join("f1"), vec![0_u8; 1024]).unwrap();
        let now = look(dir.path());
        assert_eq!(now.bytes, before.bytes + 4096 + 1024, "inside counts");
        let problem = swept(&dir, &before);
        let Some(WorkerProblem::Planted { moved, kept, .. }) = &problem else {
            panic!("not named: {problem:?}");
        };
        assert!(kept.is_empty(), "{problem:?}");
        assert_eq!(
            moved.len(),
            2,
            "the new file and the new folder, whole: {problem:?}"
        );
        assert!(!library.join("f0").exists() && library.join("r.sym").exists());
        assert!(!shipped.exists());
    }

    /// Review 4, minor 3: what goes to the quarantine still counts, and the
    /// quarantine holds at most its cap: past it a document stays and is
    /// named.
    #[test]
    fn the_quarantine_counts_and_has_a_cap() {
        let dir = project();
        let before = look(dir.path());
        std::fs::write(
            dir.path().join("notebook/cell-output/x.snxsch"),
            vec![0_u8; 2048],
        )
        .unwrap();
        let grown = look(dir.path()).bytes;
        assert!(swept(&dir, &before).is_some());
        let after_move = look(dir.path());
        assert_eq!(after_move.bytes, grown, "moving launders no byte");
        assert_eq!(after_move.quarantine_bytes, 2048);
        assert!(fits_quarantine(0, QUARANTINE_BYTES));
        assert!(
            !fits_quarantine(QUARANTINE_BYTES, 1),
            "a full quarantine takes none"
        );
        assert!(!fits_quarantine(QUARANTINE_BYTES - 10, 11));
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
        std::fs::create_dir_all(dir.path().join("notebook/cell-output")).unwrap();
        let before = look(dir.path());
        let main = dir.path().join("notebook/design.snxnbk");
        let open = dir.path().join("notebook/cell-output/chapter.snxnbk");
        std::fs::write(&main, "= New\n").unwrap();
        std::fs::write(&open, "= Open in a tab\n").unwrap();
        assert_eq!(
            sweep(
                dir.path(),
                &before,
                before.bytes,
                "run-8",
                std::slice::from_ref(&open)
            ),
            None
        );
        assert!(main.exists() && open.exists());
    }

    #[test]
    fn a_signex_document_changed_in_place_is_named() {
        let dir = project();
        let sheet = dir
            .path()
            .join("notebook/cell-output/attachments/board.snxsch");
        std::fs::write(&sheet, "sheet\n").unwrap();
        let before = look(dir.path());
        std::fs::write(&sheet, "sheet changed by a cell\n").unwrap();
        assert!(matches!(
            swept(&dir, &before),
            Some(WorkerProblem::Planted { changed, .. }) if changed.len() == 1
        ));
        assert!(sheet.exists(), "named, not moved");
    }

    /// Review 3, minor 1: the person's own save of the main notebook or an
    /// open file during the run is not named as a cell's change.
    #[test]
    fn the_apps_own_save_during_the_run_is_not_named() {
        let dir = project();
        let open = dir.path().join("notebook/cell-output/chapter.snxnbk");
        std::fs::write(&open, "= Chapter\n").unwrap();
        let before = look(dir.path());
        std::fs::write(dir.path().join("notebook/design.snxnbk"), "= Saved\n").unwrap();
        std::fs::write(&open, "= Chapter, saved\n").unwrap();
        assert_eq!(
            sweep(
                dir.path(),
                &before,
                before.bytes,
                "run-10",
                std::slice::from_ref(&open)
            ),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_new_link_or_fifo_is_removed_and_fails_the_cell() {
        let dir = project();
        let before = look(dir.path());
        let link = dir.path().join("notebook/cell-output/k.png");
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

    /// Review of the 2026-11-28 rulings, minor 2: compiled or packed Python
    /// a cell wrote into `notebook/cell-output/` fails that run, named
    /// (no later run starts while it is there); one already there before
    /// is the pre-run check's to name.
    #[test]
    fn packed_python_a_cell_wrote_fails_its_run() {
        let dir = project();
        let out = project_path(dir.path(), "notebook/cell-output");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("old.zip"), "x").unwrap();
        let before = look(dir.path());
        assert_eq!(swept(&dir, &before), None, "not new in this run");
        for written in ["results.zip", "__pycache__", "helpers.pyc"] {
            let before = look(dir.path());
            let path = out.join(written);
            if written == "__pycache__" {
                std::fs::create_dir(&path).unwrap();
            } else {
                std::fs::write(&path, "x").unwrap();
            }
            assert_eq!(
                swept(&dir, &before),
                Some(WorkerProblem::PackedFileWritten {
                    path: path.display().to_string()
                }),
                "{written}"
            );
        }
        // Outside notebook/cell-output/ a zip is no import: not named here.
        let before = look(dir.path());
        std::fs::write(dir.path().join(".signex/cells/r.zip"), "x").unwrap();
        assert_eq!(swept(&dir, &before), None);
    }

    /// Review of the 2026-11-28 rulings, M1: a hard link in a write folder
    /// is seen by the look, and one made during the run fails the cell,
    /// named; the file is left where it is.
    #[cfg(unix)]
    #[test]
    fn a_hard_link_made_during_the_run_fails_the_cell() {
        let dir = project();
        std::fs::create_dir_all(dir.path().join("notebook/cell-output")).unwrap();
        let own = dir.path().join("notebook/cell-output/a.csv");
        std::fs::write(&own, "t,v\n").unwrap();
        let before = look(dir.path());
        assert_eq!(before.hard_linked, None);
        let second = dir.path().join("notebook/cell-output/b.csv");
        std::fs::hard_link(&own, &second).unwrap();
        let after = look(dir.path());
        assert!(after.hard_linked.is_some());
        assert!(
            matches!(
                swept(&dir, &before),
                Some(WorkerProblem::HardLinkedFile { .. })
            ),
            "named"
        );
        assert!(own.exists() && second.exists(), "nothing removed");
    }

    /// Review of PR #3276, major 1: a folder the walk cannot list (made
    /// 0o300, write and enter but no read) hides its bytes from the quota;
    /// the look notes it and the quota check stops the run, naming it, and
    /// so does the sweep after.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_listed_stops_the_run() {
        use std::os::unix::fs::PermissionsExt as _;
        // SAFETY: geteuid only reads the process's credentials.
        if unsafe { libc::geteuid() } == 0 {
            eprintln!("skipped: root lists every folder");
            return;
        }
        let dir = project();
        let before = look(dir.path());
        assert_eq!(before.unlisted, None);
        let hidden = project_path(dir.path(), "notebook/cell-output/h");
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::write(hidden.join("fill"), vec![0_u8; 4096]).unwrap();
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o300)).unwrap();
        let now = look(dir.path());
        let swept = swept(&dir, &before);
        std::fs::set_permissions(&hidden, std::fs::Permissions::from_mode(0o700)).unwrap();
        let named = Some(WorkerProblem::FolderNotListed {
            path: hidden.display().to_string(),
        });
        assert_eq!(now.unlisted.as_deref(), Some(hidden.as_path()));
        assert_eq!(over_quota(before.bytes, &now), named, "while it runs");
        assert_eq!(swept, named, "after it");
        // A folder not made yet, or removed meanwhile, is no such folder.
        let fresh = tempfile::tempdir().unwrap();
        assert_eq!(look(fresh.path()).unlisted, None);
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
        // Review 4, minor 7: a folder too full to count is named.
        let cut = Snapshot {
            cut: Some(PathBuf::from("/p/notebook/cell-output/data")),
            ..Snapshot::default()
        };
        assert!(
            matches!(over_quota(10, &cut), Some(WorkerProblem::TooManyEntries { folder, .. })
                if folder == "/p/notebook/cell-output/data"),
            "uncounted is refused, and named"
        );
    }

    /// A cell can make a folder tree thousands of levels deep: the walk
    /// holds no handle and no stack frame per level. Run on a small stack,
    /// a walk that recurses overflows it. The path stays under macOS's
    /// 1024-byte limit, so the levels are few and the stack is small.
    fn deep_tree(project: &tempfile::TempDir, levels: usize) -> PathBuf {
        let mut deep = project.path().join("notebook/cell-output");
        for _ in 0..levels {
            deep.push("d");
        }
        deep.push("bottom.csv");
        assert!(
            deep.as_os_str().len() < 900,
            "{} bytes",
            deep.as_os_str().len()
        );
        std::fs::create_dir_all(deep.parent().unwrap()).unwrap();
        std::fs::write(&deep, "12345").unwrap();
        deep
    }

    fn on_small_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(32 * 1024)
            .spawn(work)
            .unwrap()
            .join()
            .unwrap()
    }

    #[test]
    fn a_very_deep_folder_tree_is_walked_without_recursion() {
        let dir = project();
        deep_tree(&dir, 300);
        let root = dir.path().to_path_buf();
        let snapshot = on_small_stack(move || look(&root));
        assert_eq!(snapshot.unlisted, None);
        assert_eq!(snapshot.bytes, 5);
    }

    #[test]
    fn the_bytes_of_a_very_deep_tree_are_counted_without_recursion() {
        let dir = project();
        deep_tree(&dir, 300);
        let top = dir.path().join("notebook/cell-output/d");
        assert_eq!(on_small_stack(move || tree_bytes(&top)), 5);
    }

    /// A project with a chain of `levels` folders under the cell output,
    /// each holding `files` one-byte files and the next folder: `levels *
    /// (files + 1)` entries in all.
    fn chain_project(levels: usize, files: usize) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut folder = dir.path().join("notebook/cell-output");
        for level in 0..levels {
            std::fs::create_dir_all(&folder).unwrap();
            for file in 0..files {
                std::fs::write(folder.join(format!("f{file}")), "x").unwrap();
            }
            folder.push(format!("d{level}"));
        }
        // The last folder, the one the final level lists.
        std::fs::create_dir_all(&folder).unwrap();
        dir
    }

    /// Entries are counted as they are read into a level, so a chain of
    /// folders that together pass the cap cuts the walk; the cut names a
    /// folder, and `over_quota` reads it as too many entries.
    #[test]
    fn a_chain_of_folders_past_the_cap_cuts_the_walk() {
        let dir = chain_project(6, 3);
        let mut peak = 0;
        let snapshot = look_capped(dir.path(), 15, &mut peak);
        assert!(snapshot.cut.is_some(), "{snapshot:?}");
        assert!(matches!(
            over_quota(0, &snapshot),
            Some(WorkerProblem::TooManyEntries { .. })
        ));
    }

    /// `folders` folders of `files` one-byte files each, side by side under
    /// `root`: the entries wait across levels whatever order they are listed
    /// in (the root's rest, then a folder's whole listing).
    fn crowded_folders(root: &Path, folders: usize, files: usize) {
        for folder in 0..folders {
            let folder = root.join(format!("d{folder}"));
            std::fs::create_dir_all(&folder).unwrap();
            for file in 0..files {
                std::fs::write(folder.join(format!("f{file}")), "x").unwrap();
            }
        }
    }

    /// What the levels hold at once never passes the cap: the first
    /// crowded folder, with the rest of the root still waiting (9 + 10 =
    /// 19 entries), is not listed under a cap of 15; the walk is cut in it
    /// and no file in it is handled. A walk that counts an entry only when
    /// it handles it holds 19 there, and walks on into the files.
    #[test]
    fn a_crowded_folder_under_a_waiting_root_is_not_held_past_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("notebook/cell-output");
        crowded_folders(&output, 10, 10);
        let mut peak = 0;
        let snapshot = look_capped(dir.path(), 15, &mut peak);
        let cut = snapshot.cut.as_deref().expect("a cut");
        assert!(cut != output && cut.starts_with(&output), "{cut:?}");
        assert_eq!(peak, 10, "the root's listing, no more");
        assert_eq!(snapshot.bytes, 0, "no file of the crossing listing");
    }

    /// Past the cut nothing in the later roots is handled or counted, the
    /// quarantine included.
    #[test]
    fn nothing_after_the_cut_is_walked() {
        let dir = tempfile::tempdir().unwrap();
        let first = project_path(dir.path(), CELL_WRITE_FOLDERS[0]);
        let second = project_path(dir.path(), CELL_WRITE_FOLDERS[1]);
        let quarantine = project_path(dir.path(), QUARANTINE);
        for folder in [&first, &second, &quarantine] {
            std::fs::create_dir_all(folder).unwrap();
        }
        for file in 0..5 {
            std::fs::write(first.join(format!("f{file}")), "x").unwrap();
        }
        std::fs::write(second.join("later"), "x").unwrap();
        std::fs::write(quarantine.join("moved"), "x").unwrap();
        let snapshot = look_capped(dir.path(), 3, &mut 0);
        assert_eq!(snapshot.cut, Some(first));
        assert_eq!((snapshot.bytes, snapshot.quarantine_bytes), (0, 0));
        assert!(snapshot.marks.is_empty(), "{snapshot:?}");
    }

    /// The bytes of a tree are counted from listings held within the cap;
    /// a tree past it counts as too big for the quarantine.
    #[test]
    fn the_bytes_of_a_tree_are_counted_within_the_cap_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("tree");
        crowded_folders(&top, 10, 10);
        let mut peak = 0;
        assert_eq!(tree_bytes_capped(&top, 15, &mut peak), u64::MAX);
        assert_eq!(peak, 10, "the top's listing, no more");
        let mut peak = 0;
        assert_eq!(tree_bytes_capped(&top, 110, &mut peak), 100);
        assert!(peak <= 110, "held {peak}");
        assert!(!fits_quarantine(0, u64::MAX));
    }

    /// A tree that fits the cap is walked to its end: every file counted,
    /// no cut.
    #[test]
    fn a_tree_just_under_the_cap_is_walked_fully() {
        // 6 levels of 3 files and a folder: 24 entries.
        let dir = chain_project(6, 3);
        let mut peak = 0;
        let snapshot = look_capped(dir.path(), 24, &mut peak);
        assert_eq!(snapshot.cut, None);
        assert_eq!(snapshot.bytes, 18);
        assert!(peak <= 24, "held {peak}");
    }

    /// The first path the walk names (a hard link) is the first in the
    /// listing's own order, each folder's contents before its next entry.
    #[cfg(unix)]
    #[test]
    fn the_walk_names_the_first_hard_link_in_listing_order() {
        use std::os::unix::fs::MetadataExt as _;
        fn first_linked(dir: &Path) -> Option<PathBuf> {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                let meta = std::fs::symlink_metadata(&path).unwrap();
                if meta.is_dir() {
                    if let Some(found) = first_linked(&path) {
                        return Some(found);
                    }
                } else if meta.nlink() > 1 {
                    return Some(path);
                }
            }
            None
        }
        let dir = project();
        let output = dir.path().join("notebook/cell-output");
        for index in 0..12 {
            let folder = output.join(format!("folder{index}"));
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("own"), "x").unwrap();
            std::fs::hard_link(folder.join("own"), folder.join("second")).unwrap();
            std::fs::write(output.join(format!("file{index}")), "x").unwrap();
            std::fs::hard_link(
                output.join(format!("file{index}")),
                output.join(format!("link{index}")),
            )
            .unwrap();
        }
        let snapshot = look(dir.path());
        assert_eq!(snapshot.hard_linked, first_linked(&output));
    }
}
