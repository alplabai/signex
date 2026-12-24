//! The Save Project As writes, on the blocking pool (never in `update`). A
//! newer-minor project's keys check runs first and can stop the copy before
//! anything is written. The target is checked again, every listed file is
//! read from the original folder (or taken from its unsaved edits, encoded in
//! `update`) and written into the new one with the atomic writer, and the
//! `.snxprj` goes last. A failure takes back what this call wrote. Nothing in
//! the original folder is ever written.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use signex_types::atomic_io::atomic_write;

use super::dropped_keys::dropped_from_file;
use super::pictures::PlacedPictures;
use super::plan::{CopyPlan, Listed};
use crate::app::handlers::document_files::new_project::{NewProjectLayout, resolve_new_project};
use crate::app::handlers::document_files::store_create::StoreFiles;

/// One file of the copy: where it is read, and its path in the new folder.
pub(super) type CopyFile = (PathBuf, PathBuf);

/// One write of the copy: where it is read, its path in the new folder, and
/// its bytes when the writer already holds them (a picture).
type QueuedFile<'a> = (&'a Path, PathBuf, Option<Vec<u8>>);

/// What a Save of the copy came to when nothing failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CopyOutcome {
    /// The copy is on disk; its new `.snxprj`.
    Written(PathBuf),
    /// Nothing was written: the copy of a newer-minor project would leave
    /// out or change these keys of its `.snxprj`, and the person has not
    /// agreed to all of them.
    NotKept(Vec<String>),
}

/// Write the copy `plan` describes, unless its keys check names a key the
/// plan has not accepted; then nothing is written.
pub(crate) fn write_copy(plan: &CopyPlan) -> Result<CopyOutcome, String> {
    write_copy_by(plan, None)
}

/// [`write_copy`], through the document store when `store` is given: its
/// creation takes back what a failure leaves.
pub(crate) fn write_copy_by(
    plan: &CopyPlan,
    store: Option<&mut StoreFiles>,
) -> Result<CopyOutcome, String> {
    if let Some(check) = &plan.keys_check {
        let folder = plan.location.join(&plan.name);
        let dropped = dropped_from_file(&check.source_file, &plan.name, &folder)?;
        if !dropped.iter().all(|key| check.accepted.contains(key)) {
            return Ok(CopyOutcome::NotKept(dropped));
        }
    }
    write_files(plan, store).map(CopyOutcome::Written)
}

/// How one new file of the copy is written.
type Put<'a> = &'a mut dyn FnMut(&Path, &[u8]) -> Result<(), String>;

/// The writes of the copy. Returns the new `.snxprj`.
fn write_files(plan: &CopyPlan, store: Option<&mut StoreFiles>) -> Result<PathBuf, String> {
    let chosen = plan.location.join(format!("{}.snxprj", plan.name));
    // Refuses a folder that exists and is not empty, a project folder, and a
    // place inside a project (the open one included).
    let target = resolve_new_project(&chosen, NewProjectLayout::NamedFolder)
        .map_err(|e| format!("{e:#}"))?;
    let folder = target.folder.clone();
    if folder.starts_with(&plan.source_dir) {
        return Err(format!(
            "{} is inside the project's own folder; pick a location outside it",
            folder.display()
        ));
    }
    let files = expand(&plan.source_dir, &plan.listed, &plan.unsaved)?;
    let folder_existed = folder.exists();
    let mut written: Vec<PathBuf> = Vec::new();
    let to = (folder.as_path(), target.project_path.as_path());
    if let Some(store) = store {
        let mut put = |to: &Path, bytes: &[u8]| {
            let created = store.create_with_folders(to, bytes);
            created.map_err(|why| why.to_string())
        };
        write_all(plan, &files, to, &mut written, &mut put)?;
    } else {
        let mut put = |to: &Path, bytes: &[u8]| atomic_write(to, bytes).map_err(|e| e.to_string());
        if let Err(why) = write_all(plan, &files, to, &mut written, &mut put) {
            roll_back(&written, &folder, folder_existed);
            return Err(why);
        }
    }
    say_left_behind(plan, &written, &folder);
    Ok(target.project_path)
}

/// The most names of what a copy leaves behind Messages lists.
const LEFT_BEHIND_NAMED: usize = 20;

/// Messages: what the project folder holds that the finished copy does not.
/// A folder that cannot be read is said too; the copy stands either way.
fn say_left_behind(plan: &CopyPlan, written: &[PathBuf], folder: &Path) {
    let copied: Vec<PathBuf> = written
        .iter()
        .filter_map(|file| file.strip_prefix(folder).ok())
        .map(Path::to_path_buf)
        .chain(plan.source_file.file_name().map(PathBuf::from))
        .collect();
    let left = match left_behind(&plan.source_dir, &copied) {
        Ok(left) => left,
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "Save Project As: what the copy leaves behind is not known: {why}"
            ));
            return;
        }
    };
    for rel in left.iter().take(LEFT_BEHIND_NAMED) {
        crate::diagnostics::log_info(format!(
            "Save Project As: {} is not in the copy",
            rel.display()
        ));
    }
    if let Some(more) = left.len().checked_sub(LEFT_BEHIND_NAMED + 1) {
        crate::diagnostics::log_info(format!(
            "Save Project As: {} more files and folders are not in the copy",
            more + 1
        ));
    }
}

/// What is under `dir` and not in `copied`, sorted: a folder nothing was
/// copied from by its name alone, else each entry in it. A link is named and
/// not followed.
pub(super) fn left_behind(dir: &Path, copied: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut left = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(at) = folders.pop() {
        let failed = |e: std::io::Error| format!("could not read {}: {e}", dir.join(&at).display());
        for entry in std::fs::read_dir(dir.join(&at)).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let rel = at.join(entry.file_name());
            let is_dir = entry.file_type().map_err(failed)?.is_dir();
            if is_dir && copied.iter().any(|file| file.starts_with(&rel)) {
                folders.push(rel);
            } else if !copied.contains(&rel) {
                left.push(rel);
            }
        }
    }
    left.sort();
    Ok(left)
}

/// Write every file of the copy, then the pictures its sheets place, then
/// its `.snxprj`. A document with unsaved edits takes its bytes from memory
/// (`plan.unsaved`), every other one is read from the original folder. The
/// pictures (`pictures`, #3660) are found in the sheets as they are written
/// and join the queue once the files are done, with their bytes. `put` writes
/// one file, its folder made when missing.
fn write_all(
    plan: &CopyPlan,
    files: &[CopyFile],
    (folder, project_path): (&Path, &Path),
    written: &mut Vec<PathBuf>,
    put: Put<'_>,
) -> Result<(), String> {
    let mut placed = Some(PlacedPictures::of(
        &plan.listed,
        &plan.open_sheet_pictures,
        plan.i18n.clone(),
    ));
    let mut queue: VecDeque<QueuedFile<'_>> = (files.iter())
        .map(|(from, rel)| (from.as_path(), rel.clone(), None))
        .collect();
    loop {
        let Some((from, rel, held)) = queue.pop_front() else {
            // The files are written: the pictures their sheets place follow,
            // once, even when there were no files.
            let Some(sheets) = placed.take() else {
                break;
            };
            let pictures = sheets.read(&plan.source_dir, &plan.pictures, files);
            let source = plan.source_dir.as_path();
            queue.extend(
                pictures
                    .into_iter()
                    .map(|(rel, bytes)| (source, rel, Some(bytes))),
            );
            continue;
        };
        let to = folder.join(&rel);
        let edited = held.as_ref().or_else(|| {
            (plan.unsaved.iter())
                .find(|(unsaved, _)| *unsaved == rel)
                .map(|(_, bytes)| bytes)
        });
        if let (Some(bytes), Some(placed)) = (edited, placed.as_mut()) {
            placed.note(&rel, bytes);
        }
        let write = match edited {
            Some(bytes) => put(&to, bytes),
            None => {
                let bytes = std::fs::read(from)
                    .map_err(|e| format!("could not read {}: {e}", from.display()))?;
                if let Some(placed) = placed.as_mut() {
                    placed.note(&rel, &bytes);
                }
                put(&to, &bytes)
            }
        };
        write.map_err(|e| format!("could not write {}: {e}", to.display()))?;
        written.push(to);
    }
    put(project_path, &plan.project_bytes)
        .map_err(|e| format!("could not write {}: {e}", project_path.display()))?;
    written.push(project_path.to_path_buf());
    Ok(())
}

/// Every file `listed` stands for, each once: a sheet or board as it is, a
/// library as its manifest plus every file under its library folders (or the
/// whole folder of a library kept as one). Refused when a listed file is not
/// on disk and has no unsaved bytes in `unsaved`, so the copy never lists a
/// file it does not hold.
fn expand(
    source: &Path,
    listed: &[Listed],
    unsaved: &[super::unsaved::UnsavedCopy],
) -> Result<Vec<CopyFile>, String> {
    let mut files: Vec<CopyFile> = Vec::new();
    for item in listed {
        let rel = item.path();
        let from = source.join(rel);
        if let Listed::Library(_) = item
            && is_real_dir(&from)
        {
            walk(&from, rel, &mut files)?;
            continue;
        }
        let in_memory = unsaved.iter().any(|(path, _)| path == rel);
        if !from.is_file() && !in_memory {
            return Err(format!(
                "{} is listed by the project but is not on disk; nothing was copied",
                from.display()
            ));
        }
        push(&mut files, from, rel.to_path_buf());
        if let Listed::Library(_) = item {
            let dir = rel.parent().unwrap_or(Path::new(""));
            for (sub, _) in crate::app::library_delete::known_folders() {
                let sub_rel = dir.join(sub);
                let sub_dir = source.join(&sub_rel);
                if is_real_dir(&sub_dir) {
                    walk(&sub_dir, &sub_rel, &mut files)?;
                }
            }
        }
    }
    // An edited library document not yet on disk is part of the copy too.
    for (rel, _) in unsaved {
        push(&mut files, source.join(rel), rel.clone());
    }
    Ok(files)
}

fn push(files: &mut Vec<CopyFile>, from: PathBuf, rel: PathBuf) {
    if !files.iter().any(|(_, known)| *known == rel) {
        files.push((from, rel));
    }
}

/// Every file under `dir`, as `rel` names it. A link is not followed: it may
/// lead outside the project, and is said in Messages.
fn walk(dir: &Path, rel: &Path, files: &mut Vec<CopyFile>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("could not read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("could not read {}: {e}", dir.display()))?;
        let path = entry.path();
        let child = rel.join(entry.file_name());
        let kind = std::fs::symlink_metadata(&path)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?
            .file_type();
        if kind.is_dir() {
            walk(&path, &child, files)?;
        } else if kind.is_file() {
            push(files, path, child);
        } else {
            crate::diagnostics::log_warning(format!(
                "Save Project As: {} is a link and was not copied",
                path.display()
            ));
        }
    }
    Ok(())
}

/// A real directory: not a link leading somewhere else.
fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

/// Take back a failed copy: the files this call wrote, then the folders that
/// emptied, deepest first, and the new folder itself when this call made it.
/// Best effort; a leftover is said in Messages.
fn roll_back(written: &[PathBuf], folder: &Path, folder_existed: bool) {
    for file in written {
        if let Err(e) = std::fs::remove_file(file) {
            crate::diagnostics::log_warning(format!(
                "Save Project As: could not remove {} after a failure: {e}",
                file.display()
            ));
        }
    }
    let mut dirs: Vec<&Path> = written
        .iter()
        .flat_map(|file| file.ancestors().skip(1))
        .filter(|dir| dir.starts_with(folder) && *dir != folder)
        .collect();
    dirs.sort_by(|a, b| {
        b.components()
            .count()
            .cmp(&a.components().count())
            .then_with(|| a.cmp(b))
    });
    dirs.dedup();
    for dir in dirs {
        // A folder that still holds something stays.
        if let Err(e) = std::fs::remove_dir(dir)
            && e.kind() != std::io::ErrorKind::DirectoryNotEmpty
        {
            crate::diagnostics::log_warning(format!(
                "Save Project As: could not remove {} after a failure: {e}",
                dir.display()
            ));
        }
    }
    if !folder_existed && let Err(e) = std::fs::remove_dir(folder) {
        crate::diagnostics::log_warning(format!(
            "Save Project As: could not remove {} after a failure: {e}",
            folder.display()
        ));
    }
}
