//! Each operation over a real temporary folder.

use std::path::Path;

use crate::{FsError, absolute, list_dir, read_capped, write_atomic};

fn put(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("fixture file");
    path
}

#[test]
fn a_file_within_the_cap_is_read_whole() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = put(dir.path(), "a.snxsch", b"hello");

    assert_eq!(read_capped(&path, 5).expect("read"), b"hello");
    assert_eq!(read_capped(&path, 1024).expect("read"), b"hello");
}

#[test]
fn a_file_over_the_cap_is_an_error_not_a_prefix() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = put(dir.path(), "big.snxsch", b"hello");

    let error = read_capped(&path, 4).expect_err("over the cap");

    assert!(
        matches!(error, FsError::TooLarge { max_bytes: 4, .. }),
        "{error:?}"
    );
}

#[test]
fn a_missing_file_is_not_found() {
    let dir = tempfile::tempdir().expect("tempdir");

    let error = read_capped(&dir.path().join("gone.snxsch"), 10).expect_err("missing");

    assert!(matches!(error, FsError::NotFound(_)), "{error:?}");
}

#[test]
fn a_folder_is_not_a_regular_file() {
    let dir = tempfile::tempdir().expect("tempdir");

    let error = read_capped(dir.path(), 10).expect_err("a folder");

    assert!(matches!(error, FsError::NotAFile(_)), "{error:?}");
}

#[test]
fn a_listing_is_sorted_by_path_whatever_the_creation_order() {
    let dir = tempfile::tempdir().expect("tempdir");
    for name in ["b.snxsch", "c.snxprj", "a.snxsch"] {
        put(dir.path(), name, b"");
    }
    std::fs::create_dir(dir.path().join("sub")).expect("subfolder");

    let listed = list_dir(dir.path()).expect("list");

    let names: Vec<_> = listed
        .iter()
        .map(|p| p.file_name().expect("name").to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["a.snxsch", "b.snxsch", "c.snxprj", "sub"]);
    assert!(listed.iter().all(|p| p.starts_with(dir.path())));
}

#[test]
fn listing_a_missing_folder_is_not_found() {
    let dir = tempfile::tempdir().expect("tempdir");

    let error = list_dir(&dir.path().join("nope")).expect_err("missing");

    assert!(matches!(error, FsError::NotFound(_)), "{error:?}");
}

#[test]
fn an_atomic_write_replaces_the_file_and_leaves_no_temp_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = put(dir.path(), "report.json", b"old");

    write_atomic(&path, b"new contents").expect("write");

    assert_eq!(std::fs::read(&path).expect("read back"), b"new contents");
    assert_eq!(
        list_dir(dir.path()).expect("list"),
        [path],
        "only the target is left in the folder"
    );
}

#[test]
fn an_atomic_write_creates_a_missing_parent_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("out").join("report.txt");

    write_atomic(&path, b"x").expect("write");

    assert_eq!(std::fs::read(&path).expect("read back"), b"x");
}

/// The refusal only `signex_types::atomic_io` makes: proof the write is that
/// function and not a second copy.
#[test]
fn an_atomic_write_is_signex_types_atomic_io() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = put(dir.path(), "locked.txt", b"keep");
    let mut permissions = std::fs::metadata(&path).expect("meta").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).expect("read-only");

    let error = write_atomic(&path, b"replace").expect_err("a read-only target is refused");

    match error {
        FsError::Io { source, .. } => {
            assert!(signex_types::atomic_io::is_read_only_file_refusal(&source));
        }
        other => panic!("expected the read-only refusal, got {other:?}"),
    }
    assert_eq!(std::fs::read(&path).expect("untouched"), b"keep");
}

#[test]
fn a_relative_path_becomes_absolute_and_an_absolute_one_stays() {
    let relative = absolute(Path::new("p.snxprj")).expect("absolute");
    assert!(relative.is_absolute());
    assert!(relative.ends_with("p.snxprj"));

    let dir = tempfile::tempdir().expect("tempdir");
    let given = dir.path().join("p.snxprj");
    assert_eq!(absolute(&given).expect("absolute"), given);
}
