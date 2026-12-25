//! The blocking half of a rename or delete (#859), one file per operation.
//!
//! Each job owns plain data, touches no `Signex` state, and runs on a worker
//! thread; its result goes back to `update` as a completion message that does
//! the in-memory re-key (see `path_ops` for why that split needs a guard).

use std::path::Path;

mod delete;
mod library_rename;
mod move_file;
mod rename;

pub use delete::DeleteJob;
pub use library_rename::{LibraryRenameJob, LibraryRollbackJob};
#[cfg(test)]
use move_file::move_via_temp_name_with;
pub use rename::{ProjectEntryPatch, RenameJob, RenameJobDone};

/// Runs a blocking job on tokio's blocking pool. A worker that panicked or was
/// cancelled comes back as text so the completion can report it.
pub async fn run_blocking<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    crate::io_ports::worker::run_job(job).await
}

/// The one create-never-replace write (#3750): the bytes land whole under a
/// name nothing held, never as an empty claim a crash could leave behind.
pub(crate) use crate::io_ports::write_new;

/// Is `target` a path strictly inside `project_root`, after symlinks and
/// `..` segments are resolved? Both paths are canonicalised, so this fails
/// closed: one that cannot be resolved is reported as not contained.
pub(crate) fn is_inside_project_root(target: &Path, project_root: &Path) -> bool {
    let (Ok(target), Ok(root)) = (target.canonicalize(), project_root.canonicalize()) else {
        return false;
    };
    target != root && target.starts_with(&root)
}

pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (a.canonicalize(), b.canonicalize()),
            (Ok(a), Ok(b)) if a == b
        )
}

#[cfg(test)]
#[path = "path_op_jobs_tests.rs"]
mod path_op_jobs_tests;

#[cfg(test)]
mod write_new_tests {
    use super::write_new;

    /// #2470: a file already at the path, made after any earlier check, is
    /// never replaced; a new name is written whole.
    #[test]
    fn a_file_already_there_is_kept_and_a_new_one_is_written() {
        let dir = tempfile::tempdir().expect("temp dir");
        let taken = dir.path().join("taken.csv");
        std::fs::write(&taken, "mine").expect("write");
        let error = write_new(&taken, b"theirs", true).expect_err("refused");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&taken).expect("read"), b"mine");

        let fresh = dir.path().join("sub").join("new.csv");
        write_new(&fresh, b"rows", true).expect("written");
        assert_eq!(std::fs::read(&fresh).expect("read"), b"rows");
    }
}
