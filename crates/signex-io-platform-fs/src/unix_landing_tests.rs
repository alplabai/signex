//! Unix (review of PR #4041, items 8, 9 and 10, and the small points): a
//! new file lands only through a create-only primitive, a temporary name is
//! removed only while it is still this write's file, a successful new write
//! reports no failed cleanup, a mode is kept only from a regular file, and a
//! folder that cannot be looked at is not taken for a moved one.

use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;

use crate::imp::{FORCE_NO_HARD_LINKS, FORCE_NO_RENAME_EXCL};
use crate::root::{BEFORE_LAND, BEFORE_MODE, BEFORE_RENAME, TEMP_CREATED};
use crate::tests::{absent, names_in};
use crate::{ConfineError, Landing, Links, RenameLanding, Root};

fn root(dir: &tempfile::TempDir) -> Root {
    Root::open(dir.path()).expect("the root opens")
}

/// A new file lands by the platform's exclusive rename, with no second name
/// to remove and so no failed cleanup reported (item 9).
#[test]
fn a_new_file_lands_with_no_cleanup_note() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("new.snxsch");

    let written = root(&dir)
        .write(&target, b"bytes", Landing::New, Links::Refuse)
        .expect("written");

    assert!(written.notes.is_empty(), "{:?}", written.notes);
    assert_eq!(std::fs::read(&target).expect("reads"), b"bytes");
    assert_eq!(names_in(dir.path()), ["new.snxsch"]);
}

/// Where the exclusive rename is not available, a hard link puts the file in
/// without replacing, and the temporary name is removed (item 8).
#[test]
fn without_an_exclusive_rename_a_hard_link_lands_the_new_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("new.snxsch");
    FORCE_NO_RENAME_EXCL.with(|set| set.set(true));

    let written = root(&dir)
        .write(&target, b"bytes", Landing::New, Links::Refuse)
        .expect("written");

    assert!(written.notes.is_empty(), "{:?}", written.notes);
    assert_eq!(std::fs::read(&target).expect("reads"), b"bytes");
    assert_eq!(names_in(dir.path()), ["new.snxsch"]);
}

/// The hard link is create-only too: a file another program put at the
/// name after the check is refused and kept (item 8).
#[test]
fn a_hard_link_never_replaces_a_file_put_there_after_the_check() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("new.snxsch");
    let planted = target.clone();
    FORCE_NO_RENAME_EXCL.with(|set| set.set(true));
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&planted, b"theirs").expect("the file is written");
        }));
    });

    let written = root(&dir).write(&target, b"mine", Landing::New, Links::Refuse);

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::AlreadyExists)),
        "{written:?}"
    );
    assert_eq!(std::fs::read(&target).expect("reads"), b"theirs");
    assert_eq!(names_in(dir.path()), ["new.snxsch"]);
}

/// With neither a create-only rename nor hard links, a new file is refused
/// (`NoReplaceUnsupported`); there is no claim-then-rename fallback, and
/// nothing is left at the name or under a temporary name (item 8).
#[test]
fn without_a_create_only_primitive_a_new_file_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("new.snxsch");
    FORCE_NO_RENAME_EXCL.with(|set| set.set(true));
    FORCE_NO_HARD_LINKS.with(|set| set.set(true));

    let written = root(&dir).write(&target, b"mine", Landing::New, Links::Refuse);

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::NoReplaceUnsupported)),
        "{written:?}"
    );
    assert!(absent(&target));
    assert!(
        names_in(dir.path()).is_empty(),
        "{:?}",
        names_in(dir.path())
    );
}

/// Without a create-only rename (NFS on Linux) a rename that does not
/// replace goes by hard link: the file ends under its new name alone, and a
/// file at the target is still never replaced.
#[test]
fn without_a_create_only_rename_a_move_goes_by_hard_link() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (from, to) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    std::fs::write(&from, b"mine").expect("the file is written");
    let root = root(&dir);

    FORCE_NO_RENAME_EXCL.with(|set| set.set(true));
    root.rename(&from, &to, RenameLanding::NoReplace)
        .expect("moved");
    assert_eq!(names_in(dir.path()), ["b.snxsch"]);
    assert_eq!(std::fs::read(&to).expect("reads"), b"mine");

    let planted = from.clone();
    BEFORE_RENAME.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&planted, b"theirs").expect("the file is written");
        }));
    });
    FORCE_NO_RENAME_EXCL.with(|set| set.set(true));
    let refused = root.rename(&to, &from, RenameLanding::NoReplace).map(drop);
    assert!(
        matches!(refused, Err(ConfineError::AlreadyExists)),
        "{refused:?}"
    );
    assert_eq!(std::fs::read(&from).expect("reads"), b"theirs");
    assert_eq!(std::fs::read(&to).expect("reads"), b"mine");
}

/// The names in `folder` that end in `.tmp`.
fn temp_names(folder: &Path) -> Vec<std::ffi::OsString> {
    names_in(folder)
        .into_iter()
        .filter(|name| name.to_string_lossy().ends_with(".tmp"))
        .collect()
}

/// A temporary name that another program has put its own file at before the
/// cleanup checks it is not removed: the cleanup removes only this write's
/// own file (item 8), and says it left the name alone. (A file put there
/// between the check and the unlink is the stated limit, `Temp`.)
#[test]
fn a_cleanup_never_removes_another_programs_file_at_the_temporary_name() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("new.snxsch");
    let folder = dir.path().to_path_buf();
    FORCE_NO_RENAME_EXCL.with(|set| set.set(true));
    FORCE_NO_HARD_LINKS.with(|set| set.set(true));
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            for temp in temp_names(&folder) {
                let path = folder.join(&temp);
                std::fs::remove_file(&path).expect("the temporary file is removed");
                std::fs::write(&path, b"theirs").expect("their file is written");
            }
        }));
    });

    let written = root(&dir).write(&target, b"mine", Landing::New, Links::Refuse);

    let unwritten = written.expect_err("refused");
    assert_eq!(unwritten.notes.len(), 1, "{:?}", unwritten.notes);
    let left = temp_names(dir.path());
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(
        std::fs::read(dir.path().join(&left[0])).expect("reads"),
        b"theirs"
    );
}

/// A name swapped for a link between the check and the read of the mode to
/// keep is refused; its mode (0o777 for a link) is never copied.
#[test]
fn a_mode_is_kept_only_from_a_regular_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("a.snxsch");
    std::fs::write(&target, b"old").expect("the file is written");
    let other = dir.path().join("other.snxsch");
    std::fs::write(&other, b"other").expect("the file is written");
    let (name, lead) = (target.clone(), other.clone());
    BEFORE_MODE.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::remove_file(&name).expect("the file is removed");
            symlink(&lead, &name).expect("the link is made");
        }));
    });

    let written = root(&dir).write(&target, b"new", Landing::Replace, Links::FollowInside);

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::Link)),
        "{written:?}"
    );
    assert_eq!(std::fs::read(&other).expect("reads"), b"other");
    assert!(temp_names(dir.path()).is_empty());
}

/// A held folder whose path can no longer be looked at (no access to its
/// parent) is a missing permission, not a moved folder. Skipped as root.
#[test]
fn a_folder_that_cannot_be_looked_at_is_a_permission_needed() {
    // SAFETY: `geteuid` has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let dir = tempfile::tempdir().expect("a temp folder");
    let parent = dir.path().join("parent");
    std::fs::create_dir_all(parent.join("sheets")).expect("the folders are made");
    // The root is the parent: the walk up from `sheets` reaches it at once,
    // while looking `sheets` up by path needs the search right taken away.
    let root = Root::open(&parent).expect("the root opens");
    let locked = parent.clone();
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o444))
                .expect("the mode is set");
        }));
    });

    let written = root.write(
        &parent.join("sheets/a.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o755))
        .expect("the mode is set");

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::PermissionNeeded(_))),
        "{written:?}"
    );
}

/// An append that makes its file lands it whole; a later append adds to it
/// (item 10: the new name's folder is synced, which a test cannot see; the
/// file and its bytes are what it can).
#[test]
fn an_append_that_makes_its_file_lands_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let journal = dir.path().join("journal.jsonl");
    let root = root(&dir);
    TEMP_CREATED.with(|slot| slot.borrow_mut().take());

    root.append(&journal, b"one\n").expect("appended");
    root.append(&journal, b"two\n").expect("appended");

    assert_eq!(std::fs::read(&journal).expect("reads"), b"one\ntwo\n");
}
