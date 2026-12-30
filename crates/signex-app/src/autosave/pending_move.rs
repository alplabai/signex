//! Recovery-copy moves that have not finished (#1510), as tests write, read
//! and finish them: through the recovery store over a test's own folder,
//! which records each owed move as a small file beside the copy.

use std::path::{Path, PathBuf};

use crate::app::recovery_copies::RecoveryJob;
use crate::autosave::wording::document_path;
use crate::diagnostics::log_warning;

use super::sidecar::sidecar_path;

/// Most entries one startup pass finishes.
pub const MAX_ENTRIES_PER_PASS: usize = signex_io::MAX_OWED_MOVES_PER_PASS;

/// Write the record of a move from `old` to `new`, replacing any earlier one
/// for `old`, as a stopped run leaves it. The store's own tests pin the
/// format.
pub fn record(recovery_dir: &Path, old: &Path, new: &Path) -> Result<(), String> {
    let entry = serde_json::json!({ "old": old, "new": new }).to_string();
    let mut file = sidecar_path(recovery_dir, old).into_os_string();
    file.push(".move");
    let file = PathBuf::from(file);
    signex_types::atomic_io::atomic_write(&file, entry.as_bytes()).map_err(|e| {
        format!(
            "{e}: could not journal the recovery copy move from {}",
            file.display()
        )
    })
}

/// Drop the record of the copy leaving `old`, whose copy is gone.
pub fn clear(recovery_dir: &Path, old: &Path) {
    if let Err(why) = RecoveryJob::in_folder(recovery_dir, &[old]).remove(old) {
        log_warning(why);
    }
}

/// Drop the record of the copy leaving `old` only if it still names one of
/// `targets`.
pub fn clear_if(recovery_dir: &Path, old: &Path, targets: &[PathBuf]) {
    let documents: Vec<&Path> = [old]
        .into_iter()
        .chain(targets.iter().map(PathBuf::as_path))
        .collect();
    let job = RecoveryJob::in_folder(recovery_dir, &documents);
    if let Err(why) = job.forget_move(old, targets) {
        log_warning(why);
    }
}

/// Every recorded move as (old, new) documents.
pub fn owed(recovery_dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    paths_of(&RecoveryJob::over_store(recovery_dir).owed_moves())
}

/// Outcome of the startup pass.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Finished {
    /// Copies now under their new key.
    pub moved: usize,
    /// Moves that still fail, as (old, new) documents; their entries stay.
    pub failed: Vec<(PathBuf, PathBuf)>,
}

/// Finish every recorded move, as the start of the app does.
pub fn finish_all(recovery_dir: &Path) -> Finished {
    let done = RecoveryJob::over_store(recovery_dir).finish_moves();
    Finished {
        moved: done.moved,
        failed: paths_of(&done.failed),
    }
}

fn paths_of(owed: &[signex_io::OwedMove]) -> Vec<(PathBuf, PathBuf)> {
    owed.iter()
        .map(|owed| (document_path(&owed.from), document_path(&owed.to)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_startup_pass_finishes_at_most_the_cap_and_leaves_the_rest_journalled() {
        let tmp = tempfile::tempdir().unwrap();
        let rec = tmp.path().join("rec");
        let total = MAX_ENTRIES_PER_PASS + 3;
        for i in 0..total {
            let new = tmp.path().join(format!("new/{i}.snxsch"));
            std::fs::create_dir_all(new.parent().unwrap()).unwrap();
            std::fs::write(&new, b"saved").unwrap();
            let old = tmp.path().join(format!("old/{i}.snxsch"));
            super::super::sidecar::write(&rec, &old, b"x").unwrap();
            record(&rec, &old, &new).unwrap();
        }
        assert_eq!(finish_all(&rec).moved, MAX_ENTRIES_PER_PASS);
        assert_eq!(owed(&rec).len(), 3);
        assert_eq!(finish_all(&rec).moved, 3);
    }

    #[test]
    fn a_replayed_move_never_takes_the_copy_of_a_case_variant_file() {
        let tmp = tempfile::tempdir().unwrap();
        let rec = tmp.path().join("rec");
        // B is the lower-case twin of A's WHOLE path: A's folded key is B's key.
        let a = tmp.path().join("Dir/Sheet.snxsch");
        let b = PathBuf::from(a.to_string_lossy().to_lowercase());
        let main = tmp.path().join("Dir/Main.snxsch");
        std::fs::create_dir_all(a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        std::fs::write(&b, b"b").unwrap();
        std::fs::write(&a, b"a").unwrap();
        if std::fs::read(&b).unwrap() != b"b" {
            return; // a case-insensitive volume cannot hold both
        }
        super::super::sidecar::write(&rec, &b, b"b's edits").unwrap();
        let copy = super::super::sidecar::sidecar_path(&rec, &b);
        // A is renamed to Main and the move of "its" copy is owed.
        std::fs::rename(&a, &main).unwrap();
        record(&rec, &a, &main).unwrap();
        finish_all(&rec);
        assert_eq!(std::fs::read(&copy).unwrap(), b"b's edits");
        assert!(!super::super::sidecar::sidecar_path(&rec, &main).exists());
    }
}
