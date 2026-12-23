//! [`Root::read_own_in`] on Unix: links, a FIFO, a moved root and a folder
//! replaced after it was held.

use std::ffi::OsStr;
use std::os::unix::fs::symlink;

use super::own::AFTER_OWN_HOLD;
use super::{ConfineError, OwnName, Root};

fn project() -> (tempfile::TempDir, Root) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = Root::open(dir.path()).expect("the root opens");
    (dir, root)
}

fn read(root: &Root) -> Result<Option<Vec<u8>>, (OwnName, ConfineError)> {
    root.read_own_in(OsStr::new(".signex"), OsStr::new("j.jsonl"), 1024)
}

#[test]
fn a_link_at_the_file_name_is_refused_even_to_a_file_inside() {
    let (dir, root) = project();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    std::fs::write(dir.path().join("inside"), b"x\n").unwrap();
    symlink(
        dir.path().join("inside"),
        dir.path().join(".signex/j.jsonl"),
    )
    .unwrap();

    let refusal = read(&root).expect_err("a link is refused");

    assert!(
        matches!(refusal, (OwnName::File, ConfineError::Link)),
        "{refusal:?}"
    );
}

#[test]
fn a_link_at_the_folder_name_is_refused_as_the_folder() {
    let (dir, root) = project();
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("j.jsonl"), b"decoy\n").unwrap();
    symlink(other.path(), dir.path().join(".signex")).unwrap();

    let refusal = read(&root).expect_err("a linked folder is refused");

    assert!(
        matches!(refusal, (OwnName::Folder, ConfineError::Link)),
        "{refusal:?}"
    );
}

#[test]
fn a_fifo_at_the_file_name_is_refused_without_hanging() {
    let (dir, root) = project();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    let fifo = std::ffi::CString::new(
        dir.path()
            .join(".signex/j.jsonl")
            .into_os_string()
            .into_encoded_bytes(),
    )
    .unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);

    let refusal = read(&root).expect_err("a FIFO is refused");

    assert!(
        matches!(refusal, (OwnName::File, ConfineError::NotAFile)),
        "{refusal:?}"
    );
}

/// The root is moved and its path made a link to its own subfolder, which
/// holds a decoy `.signex`: the decoy is never read.
#[test]
fn a_moved_root_never_reads_a_decoy_at_its_old_path() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("project");
    std::fs::create_dir_all(path.join(".signex")).unwrap();
    std::fs::write(path.join(".signex/j.jsonl"), b"real\n").unwrap();
    std::fs::create_dir_all(path.join("sub/.signex")).unwrap();
    std::fs::write(path.join("sub/.signex/j.jsonl"), b"decoy\n").unwrap();
    let root = Root::open(&path).unwrap();
    let moved = parent.path().join("moved");
    std::fs::rename(&path, &moved).unwrap();
    symlink(moved.join("sub"), &path).unwrap();

    let read = read(&root);

    assert_ne!(
        read.as_ref().ok(),
        Some(&Some(b"decoy\n".to_vec())),
        "{read:?}"
    );
}

/// `.signex` is replaced after it was held, and the held one has no
/// journal: the new journal is read (or an error comes back), never `None`.
#[test]
fn a_folder_replaced_after_the_hold_is_never_reported_missing() {
    let (dir, root) = project();
    let signex = dir.path().join(".signex");
    std::fs::create_dir(&signex).unwrap();
    let base = dir.path().to_path_buf();
    AFTER_OWN_HOLD.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::rename(base.join(".signex"), base.join(".signex-old")).unwrap();
            std::fs::create_dir(base.join(".signex")).unwrap();
            std::fs::write(base.join(".signex/j.jsonl"), b"new\n").unwrap();
        }));
    });

    let read = read(&root);

    assert!(!matches!(read, Ok(None)), "{read:?}");
    assert_eq!(read.ok(), Some(Some(b"new\n".to_vec())));
}

/// Permission refusals are not retried and keep their cause. Skipped as
/// root, who passes every mode.
#[test]
fn an_unreadable_journal_is_permission_needed() {
    use std::os::unix::fs::PermissionsExt as _;
    // SAFETY: no arguments, no state.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (dir, root) = project();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    let journal = dir.path().join(".signex/j.jsonl");
    std::fs::write(&journal, b"x\n").unwrap();
    std::fs::set_permissions(&journal, std::fs::Permissions::from_mode(0o000)).unwrap();

    let refusal = read(&root).expect_err("unreadable");

    assert!(
        matches!(refusal, (OwnName::File, ConfineError::PermissionNeeded(_))),
        "{refusal:?}"
    );
}
