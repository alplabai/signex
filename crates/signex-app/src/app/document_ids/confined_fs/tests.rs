//! #3443: the confined read and write on every platform, with nothing
//! swapped.

use super::{Landing, check_read, check_write, read_file_in, write_file_in};
use crate::app::document_ids::ConfineRoots;

#[test]
fn a_file_inside_is_read_and_a_missing_one_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("notebook")).unwrap();
    let file = dir.path().join("notebook/design.snxnbk");
    std::fs::write(&file, "= Design\n").unwrap();

    let read = read_file_in(
        Some(&crate::app::document_ids::ConfineRoots::folder(dir.path())),
        &file,
    )
    .expect("read");
    let missing = read_file_in(
        Some(&crate::app::document_ids::ConfineRoots::folder(dir.path())),
        &dir.path().join("notebook/gone.snxnbk"),
    );

    assert_eq!(read, b"= Design\n");
    assert_eq!(
        missing.expect_err("missing").kind(),
        std::io::ErrorKind::NotFound
    );
}

#[test]
fn a_file_outside_is_refused_at_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("secret.txt");
    std::fs::write(&file, "secret").unwrap();

    assert!(check_read(dir.path(), &file).is_err());
    assert!(read_file_in(Some(&ConfineRoots::folder(dir.path())), &file).is_err());
    assert_eq!(
        read_file_in(None, &file).expect("a person's read"),
        b"secret"
    );
}

#[test]
fn a_read_over_the_cap_is_refused_and_one_at_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.bin");
    std::fs::write(&file, [7_u8; 10]).unwrap();

    let checked = check_read(dir.path(), &file).expect("inside");

    assert_eq!(checked.read(10).expect("fits"), vec![7; 10]);
    assert!(checked.read(9).is_err());
}

#[test]
fn a_confined_write_replaces_a_file_and_makes_its_folders() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("notebook/generated/report.snxnbk");

    write_file_in(
        Some(&crate::app::document_ids::ConfineRoots::folder(dir.path())),
        &target,
        b"first",
        Landing::Replace,
    )
    .expect("written");
    write_file_in(
        Some(&crate::app::document_ids::ConfineRoots::folder(dir.path())),
        &target,
        b"second",
        Landing::Replace,
    )
    .expect("replaced");

    assert_eq!(std::fs::read(&target).unwrap(), b"second");
    let names: Vec<_> = std::fs::read_dir(target.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["report.snxnbk"], "no temporary file left");
}

#[test]
fn a_confined_write_in_an_existing_folder_does_not_make_one() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("notebook/design.snxnbk");

    let missing = write_file_in(
        Some(&crate::app::document_ids::ConfineRoots::folder(dir.path())),
        &target,
        b"x",
        Landing::ReplaceInExistingFolder,
    );

    assert!(missing.is_err());
    assert!(!dir.path().join("notebook").exists());
}

#[test]
fn a_confined_new_write_never_replaces_what_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("out/x.pdf");

    write_file_in(
        Some(&crate::app::document_ids::ConfineRoots::folder(dir.path())),
        &target,
        b"first",
        Landing::New,
    )
    .expect("written");
    let again = write_file_in(
        Some(&crate::app::document_ids::ConfineRoots::folder(dir.path())),
        &target,
        b"second",
        Landing::New,
    );

    assert_eq!(
        again.expect_err("taken").kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"first");
}

#[test]
fn a_confined_write_outside_is_refused_at_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("x.pdf");

    assert!(check_write(dir.path(), &target).is_err());
    let roots = ConfineRoots::folder(dir.path());
    assert!(write_file_in(Some(&roots), &target, b"x", Landing::Replace).is_err());
    assert!(!target.exists());
}

/// A failed confined write does not name its target: each writer names it
/// in its own message, so the path is not said twice (#3443 review).
#[test]
fn a_failed_confined_write_leaves_naming_the_target_to_its_writer() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("notebook")).unwrap();
    let target = dir.path().join("notebook/report.pdf");
    let checked = check_write(dir.path(), &target).expect("inside at the check");
    std::fs::remove_dir(dir.path().join("notebook")).unwrap();

    let error = checked
        .write(b"x", Landing::Replace)
        .expect_err("the folder is gone");

    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    assert!(
        !error.to_string().contains("report.pdf"),
        "the target named in: {error}"
    );
}

/// `--allow-path` (2026-12-12): a confined write lands in an allowed folder
/// as in the project folder, and still nowhere else.
#[test]
fn a_confined_write_lands_in_an_allowed_folder_and_nowhere_else() {
    let dir = tempfile::tempdir().unwrap();
    let allowed = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let roots = ConfineRoots::project(dir.path(), &[allowed.path().to_path_buf()]);
    let kept = allowed.path().join("out/board.pdf");
    let barred = other.path().join("board.pdf");

    write_file_in(Some(&roots), &kept, b"x", Landing::Replace).expect("written");
    assert!(write_file_in(Some(&roots), &barred, b"x", Landing::Replace).is_err());

    assert_eq!(std::fs::read(&kept).unwrap(), b"x");
    assert!(!barred.exists());
}
