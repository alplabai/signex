//! Each operation over a real temporary folder.

use std::path::Path;

use crate::{
    FsError, absolute, create_folder, escapes_through_symlink, exists, is_folder, list_dir,
    read_capped, resolve, write_atomic,
};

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

/// The open itself never waits for a writer: the kind is judged on the
/// handle, so a FIFO named like a sheet is refused at once (#3750).
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[cfg(unix)]
#[test]
fn a_fifo_with_no_writer_is_refused_without_blocking() {
    let dir = tempfile::tempdir().expect("tempdir");
    let fifo = dir.path().join("pipe.snxsch");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());

    let error = read_capped(&fifo, 10).expect_err("a FIFO");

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

#[test]
fn a_path_inside_the_folder_does_not_escape_even_when_it_is_not_there_yet() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("images")).expect("folder");

    assert!(!escapes_through_symlink(
        dir.path(),
        &dir.path().join("images/new.png")
    ));
    assert!(!escapes_through_symlink(
        dir.path(),
        &dir.path().join("not/yet/there.png")
    ));
}

#[cfg(unix)]
#[test]
fn a_path_through_a_link_that_leaves_the_folder_escapes() {
    let project = tempfile::tempdir().expect("project");
    let outside = tempfile::tempdir().expect("outside");
    put(outside.path(), "secret.png", b"x");
    std::os::unix::fs::symlink(outside.path(), project.path().join("images")).expect("link");

    // The linked folder, a file in it, and a file not there yet below it.
    for tail in ["images", "images/secret.png", "images/new.png"] {
        assert!(
            escapes_through_symlink(project.path(), &project.path().join(tail)),
            "{tail}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_link_that_stays_inside_the_folder_does_not_escape() {
    let project = tempfile::tempdir().expect("project");
    std::fs::create_dir(project.path().join("real")).expect("folder");
    put(&project.path().join("real"), "a.png", b"x");
    std::os::unix::fs::symlink(project.path().join("real"), project.path().join("alias"))
        .expect("link");

    assert!(!escapes_through_symlink(
        project.path(),
        &project.path().join("alias/a.png")
    ));
}

#[test]
fn a_path_not_made_yet_resolves_below_its_nearest_folder_on_disk() {
    let dir = tempfile::tempdir().expect("tempdir");
    let real = std::fs::canonicalize(dir.path()).expect("canonical");

    assert_eq!(
        resolve(&dir.path().join("a").join("b")),
        Some(real.join("a").join("b"))
    );
    // `a/..` where `a` is not made: Unix asks the disk for `a` and finds
    // nothing, so `..` is the first part after the nearest real folder and
    // the path does not resolve. Windows folds `a\..` before asking the disk,
    // so the nearest part on disk is the folder itself and `b` follows it.
    // The app's `output_job::write::resolved` is the same code and does the
    // same on each platform; callers resolve lexically normalised paths.
    let through_missing = resolve(&dir.path().join("a").join("..").join("b"));
    #[cfg(unix)]
    assert_eq!(through_missing, None);
    #[cfg(windows)]
    assert_eq!(through_missing, Some(real.join("b")));
}

#[cfg(unix)]
#[test]
fn a_link_is_followed_when_a_path_resolves() {
    let project = tempfile::tempdir().expect("project");
    let outside = tempfile::tempdir().expect("outside");
    std::os::unix::fs::symlink(outside.path(), project.path().join("out")).expect("link");
    let real = std::fs::canonicalize(outside.path()).expect("canonical");

    assert_eq!(
        resolve(&project.path().join("out").join("new")),
        Some(real.join("new"))
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_nothing_does_not_resolve_but_is_there() {
    let dir = tempfile::tempdir().expect("tempdir");
    let link = dir.path().join("dangling");
    std::os::unix::fs::symlink(dir.path().join("gone"), &link).expect("link");

    assert_eq!(resolve(&link), None);
    assert!(exists(&link));
}

#[test]
fn exists_and_is_folder_tell_a_file_from_a_folder_from_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = put(dir.path(), "a.txt", b"x");

    assert!(exists(&file) && !is_folder(&file));
    assert!(exists(dir.path()) && is_folder(dir.path()));
    assert!(!exists(&dir.path().join("gone")) && !is_folder(&dir.path().join("gone")));
}

#[test]
fn a_folder_is_made_with_the_folders_above_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let deep = dir.path().join("a").join("b");

    create_folder(&deep).expect("made");
    create_folder(&deep).expect("made again is no error");

    assert!(is_folder(&deep));
}
