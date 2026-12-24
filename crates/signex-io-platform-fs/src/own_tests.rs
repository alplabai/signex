//! [`Root::read_own_in`] on every platform: what it reads, what it reports
//! missing and what it refuses, naming the folder or the file.

use std::ffi::OsStr;

use super::own::{AFTER_OWN_HOLD, BEFORE_OWN_CHECKS};
use super::{ConfineError, OwnName, Root};

const CAP: u64 = 64;

fn project() -> (tempfile::TempDir, Root) {
    let dir = tempfile::tempdir().expect("a temp dir");
    let root = Root::open(dir.path()).expect("the root opens");
    (dir, root)
}

fn read(root: &Root, folder: &str, name: &str) -> Result<Option<Vec<u8>>, (OwnName, ConfineError)> {
    root.read_own_in(OsStr::new(folder), OsStr::new(name), CAP)
}

fn refused(result: Result<Option<Vec<u8>>, (OwnName, ConfineError)>) -> (OwnName, ConfineError) {
    match result {
        Err(refusal) => refusal,
        Ok(read) => panic!("read, not refused: {read:?}"),
    }
}

#[test]
fn a_one_link_file_is_read() {
    let (dir, root) = project();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    std::fs::write(dir.path().join(".signex/j.jsonl"), b"line\n").unwrap();

    assert_eq!(
        read(&root, ".signex", "j.jsonl").unwrap(),
        Some(b"line\n".to_vec())
    );
}

#[test]
fn a_missing_folder_and_a_missing_name_are_none_and_nothing_is_made() {
    let (dir, root) = project();

    assert_eq!(read(&root, ".signex", "j.jsonl").unwrap(), None);
    assert!(super::tests::absent(&dir.path().join(".signex")));

    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    assert_eq!(read(&root, ".signex", "j.jsonl").unwrap(), None);
    assert!(super::tests::names_in(&dir.path().join(".signex")).is_empty());
}

#[test]
fn a_folder_at_the_file_name_is_refused_as_the_file() {
    let (dir, root) = project();
    std::fs::create_dir_all(dir.path().join(".signex/j.jsonl")).unwrap();

    let (name, error) = refused(read(&root, ".signex", "j.jsonl"));

    assert_eq!(name, OwnName::File);
    assert!(matches!(error, ConfineError::NotAFile), "{error:?}");
}

#[test]
fn a_file_at_the_folder_name_is_refused_as_the_folder() {
    let (dir, root) = project();
    std::fs::write(dir.path().join(".signex"), b"").unwrap();

    let (name, error) = refused(read(&root, ".signex", "j.jsonl"));

    assert_eq!(name, OwnName::Folder);
    assert!(matches!(error, ConfineError::NotAFile), "{error:?}");
}

#[test]
fn a_hard_linked_file_is_refused() {
    let (dir, root) = project();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    std::fs::write(dir.path().join("elsewhere"), b"secret\n").unwrap();
    std::fs::hard_link(
        dir.path().join("elsewhere"),
        dir.path().join(".signex/j.jsonl"),
    )
    .unwrap();

    let (name, error) = refused(read(&root, ".signex", "j.jsonl"));

    assert_eq!(name, OwnName::File);
    assert!(matches!(error, ConfineError::Link), "{error:?}");
}

#[test]
fn a_name_that_is_not_one_plain_name_is_refused_before_anything_is_opened() {
    let (_dir, root) = project();
    let mut bad = vec!["..", ".", "a/b", "", "a\0b"];
    bad.push(if cfg!(windows) { "C:\\x" } else { "/x" });
    if cfg!(windows) {
        bad.extend(["x:y", "a\\b"]);
    }

    for name in bad {
        let (which, error) = refused(read(&root, ".signex", name));
        assert_eq!(which, OwnName::File, "{name:?}");
        assert!(
            matches!(error, ConfineError::UnsupportedName),
            "{name:?}: {error:?}"
        );
        let (which, _) = refused(read(&root, name, "j.jsonl"));
        assert_eq!(which, OwnName::Folder, "{name:?}");
    }
}

#[test]
fn the_cap_is_read_and_one_byte_more_is_too_large() {
    let (dir, root) = project();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    let at = usize::try_from(CAP).unwrap();
    std::fs::write(dir.path().join(".signex/j.jsonl"), vec![b'x'; at]).unwrap();
    assert_eq!(
        read(&root, ".signex", "j.jsonl").unwrap().map(|b| b.len()),
        Some(at)
    );

    std::fs::write(dir.path().join(".signex/j.jsonl"), vec![b'x'; at + 1]).unwrap();
    let (name, error) = refused(read(&root, ".signex", "j.jsonl"));
    assert_eq!(name, OwnName::File);
    assert!(
        matches!(error, ConfineError::TooLarge { max_bytes: CAP }),
        "{error:?}"
    );
}

#[test]
fn a_file_that_grows_after_its_size_was_read_is_too_large() {
    let (dir, root) = project();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    let path = dir.path().join(".signex/j.jsonl");
    std::fs::write(&path, b"small\n").unwrap();
    let grown = path.clone();
    let at = usize::try_from(CAP).unwrap();
    BEFORE_OWN_CHECKS.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::write(grown, vec![b'x'; at + 10]).unwrap();
        }));
    });

    let (_, error) = refused(read(&root, ".signex", "j.jsonl"));

    assert!(
        matches!(error, ConfineError::TooLarge { max_bytes: CAP }),
        "{error:?}"
    );
}

/// A rotation caught between the open and its checks (the old journal has a
/// second link while it is moved aside): the lookup is made again and reads
/// the new generation whole.
#[test]
fn a_rotation_between_the_open_and_its_checks_reads_one_whole_generation() {
    let (dir, root) = project();
    let signex = dir.path().join(".signex");
    std::fs::create_dir(&signex).unwrap();
    std::fs::write(signex.join("j.jsonl"), b"old\n").unwrap();
    let ends = signex.clone();
    BEFORE_OWN_CHECKS.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::hard_link(signex.join("j.jsonl"), signex.join("j.1.jsonl")).unwrap();
            // The rotation ends before the next lookup holds the folder.
            AFTER_OWN_HOLD.with(|slot| {
                *slot.borrow_mut() = Some(Box::new(move || {
                    std::fs::remove_file(ends.join("j.jsonl")).unwrap();
                    std::fs::write(ends.join("j.jsonl"), b"new\n").unwrap();
                }));
            });
        }));
    });

    let read = read(&root, ".signex", "j.jsonl").expect("read after the rotation");

    assert_eq!(read, Some(b"new\n".to_vec()));
}
