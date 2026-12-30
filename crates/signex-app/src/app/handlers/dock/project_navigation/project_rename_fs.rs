//! The disk side of Rename Project (#1221): move the `.snxprj` and, when the
//! project folder is named after the project, the folder with it.
//!
//! Blocking and free of app state, so it runs on `spawn_blocking` and is
//! tested against a real directory.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_io::{ClosedCopy, RecordedMove};

use crate::app::ProjectRenameJob;
use crate::app::core::ports::effect::RenamedFolder;
use crate::app::core::recovery_names::folder_key;
use crate::app::recovery_copies::RecoveryJob;
use crate::app::state::CaseFold;
use crate::app::state::document_kinds::recovery_kinds;
use crate::app::state::scope::path_key_with;

/// The new folder for a project whose folder is named after it: the old
/// folder's name equals `old_stem` (ASCII-case-insensitively), so it follows
/// the project to `new_stem`. `None` for a folder with another name (or a
/// root with no parent): only the file is renamed then.
pub(super) fn folder_target(
    old_dir: &Path,
    old_stem: &str,
    new_stem: &str,
) -> Option<std::path::PathBuf> {
    let name = old_dir.file_name()?.to_str()?;
    if !name.eq_ignore_ascii_case(old_stem) {
        return None;
    }
    Some(old_dir.parent()?.join(new_stem))
}

/// Whether `a` and `b` are one path on disk (a case-only rename on a
/// case-insensitive volume names the same file or folder twice).
pub(super) fn same_path_on_disk(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Whether moving `old_dir` to `new_dir` would land on another folder.
pub(super) fn folder_collides(old_dir: &Path, new_dir: &Path) -> bool {
    new_dir.exists() && !same_path_on_disk(old_dir, new_dir)
}

/// After the folder moved from `old_dir` to `new_dir`: move the recovery
/// copies of documents under it that are not open (`open`, as spelled under
/// `old_dir`) to the keys of their new paths. A copy is keyed by its
/// document's full path, so without this a crash copy of a closed sheet
/// would stay under the old key and never be offered again. The copies of
/// open documents move through the re-key. A copy that cannot move stays
/// where it is, is logged, and is journalled so the next start finishes the
/// move; one already under the new name is resolved by the move itself: the
/// newest is offered, the other set aside.
///
/// The copy is looked for under every spelling a writer may have keyed it by
/// ([`copy_sources`]).
pub(super) fn carry_closed_moves(
    job: &RecoveryJob,
    old_dir: &Path,
    new_dir: &Path,
    open: &HashSet<PathBuf>,
    fold: CaseFold,
) {
    let Some(folder) = renamed_folder(old_dir, new_dir) else {
        return;
    };
    let mut copies = Vec::new();
    for (old, new, alt) in closed_documents(new_dir, old_dir, new_dir, open) {
        copies.extend(closed_copy(job, &old, &new, alt, fold));
    }
    job.carry_folder_moves(folder, copies);
}

/// Before the folder moves: journal the move of every closed document's copy
/// to where the document is about to be, so a crash or a failing move cannot
/// strand it. The startup pass applies an entry only once the document is
/// really at the new path. Returns the moves journalled, for
/// [`take_back_closed_moves`] when the folder move fails.
pub(super) fn record_closed_moves(
    job: &RecoveryJob,
    old_dir: &Path,
    new_dir: &Path,
    open: &HashSet<PathBuf>,
    fold: CaseFold,
) -> Vec<RecordedMove> {
    let Some(folder) = renamed_folder(old_dir, new_dir) else {
        return Vec::new();
    };
    let mut copies = Vec::new();
    for (old, new, alt) in closed_documents(old_dir, old_dir, new_dir, open) {
        copies.extend(closed_copy(job, &old, &new, alt, fold));
    }
    job.record_folder_moves(folder, copies)
}

/// The folder move failed: the copies stay where they are. Each entry written
/// for it goes, and the one it replaced comes back, so a move owed by an
/// earlier rename is not lost.
pub(super) fn take_back_closed_moves(
    job: &RecoveryJob,
    old_dir: &Path,
    new_dir: &Path,
    recorded: Vec<RecordedMove>,
) {
    if let Some(folder) = renamed_folder(old_dir, new_dir) {
        job.take_back_folder_moves(folder, recorded);
    }
}

fn renamed_folder(old_dir: &Path, new_dir: &Path) -> Option<RenamedFolder> {
    let folder = folder_key(old_dir)
        .and_then(|from| folder_key(new_dir).map(|to| RenamedFolder { from, to }));
    folder
        .map_err(|error| crate::diagnostics::log_warning(error.to_string()))
        .ok()
}

/// The names one document (as [`closed_documents`] gives it) may have its copy
/// under, the document's own spelling first; none, and a line in Messages,
/// when one of its names cannot be told.
fn closed_copy(
    job: &RecoveryJob,
    old: &Path,
    new: &Path,
    alt: PathBuf,
    fold: CaseFold,
) -> Option<ClosedCopy> {
    let mut spellings = copy_sources(old, fold);
    if alt != old {
        spellings.push(alt);
    }
    let from: Result<_, String> = spellings.iter().map(|old| job.names(old)).collect();
    from.and_then(|from| job.names(new).map(|to| ClosedCopy { from, to }))
        .map_err(crate::diagnostics::log_warning)
        .ok()
}

/// The autosaved documents found by walking `root` (the old folder before the
/// move, the new one after), as (path under `old_dir`, path under `new_dir`,
/// the `old_dir` path spelled with `/` below it), leaving out the open ones.
fn closed_documents(
    root: &Path,
    old_dir: &Path,
    new_dir: &Path,
    open: &HashSet<PathBuf>,
) -> Vec<(PathBuf, PathBuf, PathBuf)> {
    let mut found = Vec::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(rel_dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(root.join(&rel_dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let rel = rel_dir.join(entry.file_name());
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => {
                    if entry.file_name() != ".git" {
                        dirs.push(rel);
                    }
                    continue;
                }
                Ok(_) => {}
                Err(_) => continue,
            }
            let old = old_dir.join(&rel);
            if is_autosaved_document(&rel) && !open.contains(&old) {
                let alt = forward_slash_spelling(old_dir, &rel, cfg!(windows));
                found.push((old, new_dir.join(&rel), alt));
            }
        }
    }
    found
}

/// The spellings of `old` a recovery copy may be keyed by: as given, and the
/// volume's own key spelling (case-folded on a case-insensitive volume), the
/// way another open of the same file spells it. Dot segments are resolved by
/// the sidecar key itself, so they need no candidate.
fn copy_sources(old: &Path, fold: CaseFold) -> Vec<PathBuf> {
    let mut spellings = vec![old.to_path_buf()];
    let keyed = PathBuf::from(path_key_with(old, fold));
    if keyed != old {
        spellings.push(keyed);
    }
    spellings
}

/// `old_dir` joined with `rel` spelled with `/`: how a tab path is built from
/// a project's sheet list (`dir.join("sub/b.snxsch")`), so a copy written for
/// the open sheet is keyed by it on a host where `\` separates (`backslash`).
/// A build before #1510 hashed that mixed spelling as it was.
pub(super) fn forward_slash_spelling(old_dir: &Path, rel: &Path, backslash: bool) -> PathBuf {
    if !backslash {
        return old_dir.join(rel);
    }
    old_dir.join(rel.to_string_lossy().replace('\\', "/"))
}

/// The documents autosave keeps a recovery copy of.
fn is_autosaved_document(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        recovery_kinds()
            .flat_map(|kind| kind.file_extensions())
            .any(|known| e.eq_ignore_ascii_case(known))
    })
}

/// Move the project on disk: first the `.snxprj` inside its folder, then the
/// folder. If the folder cannot move (a file open elsewhere, a permission),
/// the `.snxprj` is put back, so a failure leaves the disk as it was. Both
/// targets are checked again here, right before the move.
pub(crate) fn rename_project_on_disk(job: &ProjectRenameJob) -> Result<(), String> {
    let old_file = job.old_project_file();
    let renamed_file = job.old_dir.join(format!("{}.snxprj", job.new_stem));
    if renamed_file != old_file
        && renamed_file.exists()
        && !same_path_on_disk(&old_file, &renamed_file)
    {
        return Err("A project with that name already exists.".to_string());
    }
    let moves_folder = job.old_dir != job.new_dir;
    if moves_folder && folder_collides(&job.old_dir, &job.new_dir) {
        return Err("A folder with that name already exists.".to_string());
    }
    std::fs::rename(&old_file, &renamed_file).map_err(|e| format!("Rename failed: {e}"))?;
    if !moves_folder {
        return Ok(());
    }
    if let Err(e) = std::fs::rename(&job.old_dir, &job.new_dir) {
        return Err(match std::fs::rename(&renamed_file, &old_file) {
            Ok(()) => format!("The project folder could not be renamed: {e}"),
            Err(restore) => format!(
                "The project folder could not be renamed ({e}) and {} could not be restored ({restore}); it is now {}.",
                old_file.display(),
                renamed_file.display()
            ),
        });
    }
    Ok(())
}

#[cfg(test)]
pub(crate) use in_folder::{carry_closed_copies, journal_closed_copies, unjournal_closed_copies};

/// The steps of the rename over a test's own recovery folder.
#[cfg(test)]
mod in_folder {
    use super::*;

    pub(crate) fn carry_closed_copies(
        recovery: &Path,
        old_dir: &Path,
        new_dir: &Path,
        open: &HashSet<PathBuf>,
        fold: CaseFold,
    ) {
        let job = RecoveryJob::carrying_in_folder(recovery, old_dir, new_dir, fold);
        carry_closed_moves(&job, old_dir, new_dir, open, fold);
    }

    pub(crate) fn journal_closed_copies(
        recovery: &Path,
        old_dir: &Path,
        new_dir: &Path,
        open: &HashSet<PathBuf>,
        fold: CaseFold,
    ) -> Vec<RecordedMove> {
        let job = RecoveryJob::carrying_in_folder(recovery, old_dir, new_dir, fold);
        record_closed_moves(&job, old_dir, new_dir, open, fold)
    }

    pub(crate) fn unjournal_closed_copies(
        recovery: &Path,
        old_dir: &Path,
        new_dir: &Path,
        journalled: &[RecordedMove],
    ) {
        let job = RecoveryJob::carrying_in_folder(recovery, old_dir, new_dir, CaseFold::PRESERVE);
        take_back_closed_moves(&job, old_dir, new_dir, journalled.to_vec());
    }
}

#[cfg(test)]
mod copied_file_tests {
    use super::*;

    /// A sheet named `.standard_sch` opens, and its copy stays behind today.
    #[test]
    fn the_closed_files_whose_copies_move_are_those_autosave_copies() {
        let copied = [
            "a.snxsch",
            "A.SNXPCB",
            "a.standard_pcb",
            "a.snxsym",
            "A.SnxFpt",
            "a.snxprj",
        ];
        for name in copied {
            assert!(is_autosaved_document(Path::new(name)), "{name}");
        }
        let others = [
            "a.snxblk",
            "a.snxout",
            "a.snxnbk",
            "a.snxlib",
            "a.standard_sch",
            "a.txt",
            "snxsch",
        ];
        for name in others {
            assert!(!is_autosaved_document(Path::new(name)), "{name}");
        }
    }
}
