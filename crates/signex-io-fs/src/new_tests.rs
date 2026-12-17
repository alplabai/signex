//! The exclusive creates (#3695): of two callers on one name exactly one
//! succeeds, and what is there first stays as it is.

use std::path::Path;
use std::sync::Barrier;

use crate::{FsError, create_new_folder, is_folder, list_dir, write_new};

fn assert_taken(result: Result<(), FsError>, path: &Path) {
    match result {
        Err(FsError::AlreadyExists(at)) => assert_eq!(at, path),
        other => panic!("expected AlreadyExists, got {other:?}"),
    }
}

/// `create(n)` on `n` = 0.. at the same moment, one thread each.
fn at_once(create: impl Fn(usize) -> Result<(), FsError> + Sync) -> Vec<Result<(), FsError>> {
    const CALLERS: usize = 8;
    let start = Barrier::new(CALLERS);
    let (start, create) = (&start, &create);
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..CALLERS)
            .map(|n| {
                scope.spawn(move || {
                    start.wait();
                    create(n)
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().expect("a caller"))
            .collect()
    })
}

/// The one caller of `results` that succeeded; every other was refused.
fn only_winner(results: Vec<Result<(), FsError>>, path: &Path) -> usize {
    let mut winners = Vec::new();
    for (n, result) in results.into_iter().enumerate() {
        match result {
            Ok(()) => winners.push(n),
            refused => assert_taken(refused, path),
        }
    }
    assert_eq!(winners.len(), 1, "{winners:?}");
    winners[0]
}

#[test]
fn a_second_write_is_refused_and_the_first_files_bytes_survive() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("out").join("a.zip");

    write_new(&path, b"first").expect("nothing is there");
    assert_taken(write_new(&path, b"second"), &path);

    assert_eq!(std::fs::read(&path).expect("read back"), b"first");
    assert_eq!(
        list_dir(&dir.path().join("out")).expect("list"),
        [path],
        "no temp file is left"
    );
}

#[test]
fn of_writes_at_once_exactly_one_lands_whole() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.zip");
    let content = |n: usize| vec![n as u8; 100_000];

    let results = at_once(|n| write_new(&path, &content(n)));

    let winner = only_winner(results, &path);
    assert!(std::fs::read(&path).expect("read back") == content(winner));
    assert_eq!(list_dir(dir.path()).expect("list"), [path]);
}

#[test]
fn a_folder_at_the_name_is_already_there() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("a.zip");
    std::fs::create_dir(&path).expect("folder");

    assert_taken(write_new(&path, b"x"), &path);

    assert!(is_folder(&path));
    assert_eq!(list_dir(dir.path()).expect("list"), [path]);
}

/// Another failure is not taken for "already there": here the parent is a
/// file.
#[test]
fn a_write_that_fails_otherwise_keeps_its_own_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("file");
    std::fs::write(&file, b"keep").expect("fixture file");

    let error = write_new(&file.join("a.zip"), b"x").expect_err("the parent is a file");

    assert!(matches!(error, FsError::Io { .. }), "{error:?}");
    assert_eq!(std::fs::read(&file).expect("untouched"), b"keep");
}

#[cfg(unix)]
#[test]
fn a_link_to_nothing_is_already_there_and_not_followed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path().join("gone");
    let link = dir.path().join("a.zip");
    std::os::unix::fs::symlink(&target, &link).expect("link");

    assert_taken(write_new(&link, b"x"), &link);
    assert_taken(create_new_folder(&link), &link);

    assert_eq!(std::fs::read_link(&link).expect("still a link"), target);
    assert_eq!(list_dir(dir.path()).expect("list"), [link]);
}

/// An output is as readable as any new file, not private to its owner as a
/// temp file is.
#[cfg(unix)]
#[test]
fn a_new_file_has_the_permissions_of_any_new_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let plain = dir.path().join("plain");
    std::fs::write(&plain, b"x").expect("fixture file");
    let path = dir.path().join("a.zip");

    write_new(&path, b"x").expect("write");

    let mode = |path: &Path| std::fs::metadata(path).expect("meta").permissions().mode();
    assert_eq!(mode(&path), mode(&plain));
}

#[test]
fn a_folder_is_made_by_exactly_one_caller() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("release");

    let results = at_once(|_| create_new_folder(&path));

    only_winner(results, &path);
    assert!(is_folder(&path));
    assert_taken(create_new_folder(&path), &path);
}

#[test]
fn a_new_folder_does_not_make_the_folders_above_it() {
    let dir = tempfile::tempdir().expect("tempdir");

    let error = create_new_folder(&dir.path().join("a").join("b")).expect_err("no parent");

    assert!(matches!(error, FsError::Io { .. }), "{error:?}");
    assert!(list_dir(dir.path()).expect("list").is_empty());
}
