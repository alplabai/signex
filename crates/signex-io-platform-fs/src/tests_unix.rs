//! Unix: the handle-based confine scenarios decided 2026-12-16 (Hakan;
//! write-ledger.md, B7), each with its exact outcome. A folder moved or
//! swapped while a write holds it is staged with the `BEFORE_LAND` hook.

use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};

use crate::root::{BEFORE_LAND, FAIL_PERMISSION_COPY, TEMP_CREATED};
use crate::tests::absent;
use crate::{ConfineError, Landing, Links, RenameLanding, Root, Unwritten, WriteWarning, Written};

/// A project with `sheets/a.snxsch`, and a folder outside it holding a file
/// of the same name.
struct Scene {
    project: tempfile::TempDir,
    outside: tempfile::TempDir,
}

impl Scene {
    fn new() -> Self {
        let project = tempfile::tempdir().expect("a temp folder");
        let outside = tempfile::tempdir().expect("a temp folder");
        std::fs::create_dir(project.path().join("sheets")).expect("the folder is made");
        std::fs::write(project.path().join("sheets/a.snxsch"), "inside")
            .expect("the file is written");
        std::fs::write(outside.path().join("a.snxsch"), "secret").expect("the file is written");
        Self { project, outside }
    }

    fn dir(&self) -> &Path {
        self.project.path()
    }

    fn root(&self) -> Root {
        Root::open(self.dir()).expect("the root opens")
    }

    fn file(&self) -> PathBuf {
        self.dir().join("sheets/a.snxsch")
    }

    fn secret(&self) -> PathBuf {
        self.outside.path().join("a.snxsch")
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names = std::fs::read_dir(folder)
            .and_then(|entries| {
                entries
                    .map(|entry| {
                        entry.map(|entry| entry.file_name().to_string_lossy().into_owned())
                    })
                    .collect::<std::io::Result<Vec<_>>>()
            })
            .expect("the folder lists");
        names.sort();
        names
    }
}

fn on_land(hook: impl FnOnce() + 'static) {
    BEFORE_LAND.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
}

/// Scenario 1: a link at the name that leads to a regular file inside is
/// written through, in place, and the link is kept; a write that does not
/// follow links refuses it.
#[test]
fn a_link_inside_is_written_through_and_kept() {
    let scene = Scene::new();
    let link = scene.dir().join("alias.snxsch");
    symlink(scene.file(), &link).expect("the link is made");
    let root = scene.root();

    let refused = root.write(&link, b"no", Landing::Replace, Links::Refuse);
    root.write(&link, b"through", Landing::Replace, Links::FollowInside)
        .expect("written through");

    assert!(matches!(refused, Err(ref e) if matches!(e.cause, ConfineError::Link)));
    assert_eq!(
        std::fs::read(scene.file()).expect("the file reads"),
        b"through"
    );
    let meta = std::fs::symlink_metadata(&link).expect("the entry stats");
    assert!(meta.file_type().is_symlink(), "the link is kept");
    assert_eq!(root.read(&link, 1024).expect("read through"), b"through");
}

/// Scenario 2: a link that leads out of the root is refused on read and on
/// write, the file outside untouched and the link kept.
#[test]
fn a_link_out_of_the_root_is_a_refused_reference() {
    let scene = Scene::new();
    let link = scene.dir().join("sheets/out.snxsch");
    symlink(scene.secret(), &link).expect("the link is made");
    let root = scene.root();

    let read = root.read(&link, 1024);
    let write = root.write(&link, b"planted", Landing::Replace, Links::FollowInside);

    assert!(matches!(read, Err(ConfineError::Outside)), "{read:?}");
    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{write:?}"
    );
    assert_eq!(
        std::fs::read(scene.secret()).expect("the file reads"),
        b"secret"
    );
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("the link stats")
            .file_type()
            .is_symlink()
    );
}

/// Scenario 3: a dangling link is refused on read and on write, and the
/// write creates nothing where it points.
#[test]
fn a_dangling_link_is_refused_and_creates_nothing() {
    let scene = Scene::new();
    let link = scene.dir().join("sheets/dangling.snxsch");
    let pointee = scene.dir().join("sheets/not-yet.snxsch");
    symlink(&pointee, &link).expect("the link is made");
    let root = scene.root();

    let read = root.read(&link, 1024);
    let write = root.write(&link, b"x", Landing::Replace, Links::FollowInside);

    assert!(matches!(read, Err(ConfineError::Outside)), "{read:?}");
    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{write:?}"
    );
    assert!(absent(&pointee), "nothing created where it points");
}

/// Scenario 4: the folder a write holds is moved before the write lands:
/// `MissingParentDir`, nothing lands in the moved folder and no temporary
/// file is left there.
#[test]
fn a_folder_moved_while_held_is_a_missing_parent_and_gets_nothing() {
    let scene = Scene::new();
    let target = scene.dir().join("sheets/b.snxsch");
    let moved = scene.dir().join("moved");
    let (from, to) = (scene.dir().join("sheets"), moved.clone());
    on_land(move || std::fs::rename(from, to).expect("the rename succeeds"));

    let write = scene
        .root()
        .write(&target, b"x", Landing::Replace, Links::FollowInside);

    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::MissingParentDir)),
        "{write:?}"
    );
    assert_eq!(Scene::names(&moved), ["a.snxsch"]);
}

/// A folder swapped for a link out of the root while a write holds it: the
/// write lands nowhere, inside or outside.
#[test]
fn a_folder_swapped_for_a_link_while_held_gets_nothing() {
    let scene = Scene::new();
    let target = scene.dir().join("sheets/b.snxsch");
    let (folder, away, outside) = (
        scene.dir().join("sheets"),
        scene.dir().join("away"),
        scene.outside.path().to_path_buf(),
    );
    on_land(move || {
        std::fs::rename(&folder, away).expect("the rename succeeds");
        symlink(outside, &folder).expect("the link is made");
    });

    let write = scene
        .root()
        .write(&target, b"x", Landing::Replace, Links::FollowInside);

    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::MissingParentDir)),
        "{write:?}"
    );
    assert_eq!(Scene::names(scene.outside.path()), ["a.snxsch"]);
    assert_eq!(Scene::names(&scene.dir().join("away")), ["a.snxsch"]);
}

/// Through a link inside the root that leads out of it, every place is
/// refused as outside, whether or not it exists there: a refusal tells
/// nothing about what is outside the root.
#[test]
fn a_place_through_a_link_out_is_outside_whether_or_not_it_exists() {
    let scene = Scene::new();
    let link = scene.dir().join("out");
    symlink(scene.outside.path(), &link).expect("the link is made");
    let root = scene.root();

    let there = root.read(&link.join("a.snxsch"), 64);
    let missing = root.read(&link.join("gone.snxsch"), 64);
    let missing_folder = root.write(
        &link.join("gone/a.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );
    let missing_sub = root.sub_root(&link.join("gone")).map(drop);
    let made_there = root.create_folders(&link.join("new"));
    let made_deeper = root.create_folders(&link.join("gone/new"));

    assert!(
        matches!(made_there, Err(ConfineError::Outside)),
        "{made_there:?}"
    );
    assert!(
        matches!(made_deeper, Err(ConfineError::Outside)),
        "{made_deeper:?}"
    );
    assert!(absent(&scene.outside.path().join("new")));
    assert!(absent(&scene.outside.path().join("gone")));
    assert!(matches!(there, Err(ConfineError::Outside)), "{there:?}");
    assert!(matches!(missing, Err(ConfineError::Outside)), "{missing:?}");
    assert!(
        matches!(missing_folder, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{missing_folder:?}"
    );
    assert!(
        matches!(missing_sub, Err(ConfineError::Outside)),
        "{missing_sub:?}"
    );
}

/// Through a link out of the root, a place that cannot be reached for
/// another reason (a folder without access, a file where a folder would be)
/// is still `Outside`, never the error found outside.
#[test]
fn a_place_through_a_link_out_is_outside_whatever_the_error_there() {
    let scene = Scene::new();
    let outside = scene.outside.path();
    let locked = outside.join("locked");
    std::fs::create_dir(&locked).expect("the folder is made");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000))
        .expect("the mode is set");
    let link = scene.dir().join("out");
    symlink(outside, &link).expect("the link is made");
    let root = scene.root();

    let through_file = root.read(&link.join("a.snxsch/x"), 64);
    let through_locked = root.read(&link.join("locked/x"), 64);
    let write_locked = root.write(
        &link.join("locked/x/a.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );
    let made_through_file = root.create_folders(&link.join("a.snxsch/x"));
    let made_through_locked = root.create_folders(&link.join("locked/x"));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755))
        .expect("the mode is set");

    assert!(
        matches!(made_through_file, Err(ConfineError::Outside)),
        "{made_through_file:?}"
    );
    assert!(
        matches!(made_through_locked, Err(ConfineError::Outside)),
        "{made_through_locked:?}"
    );
    assert!(absent(&locked.join("x")));
    assert!(
        matches!(through_file, Err(ConfineError::Outside)),
        "{through_file:?}"
    );
    assert!(
        matches!(through_locked, Err(ConfineError::Outside)),
        "{through_locked:?}"
    );
    assert!(
        matches!(write_locked, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{write_locked:?}"
    );
}

/// An append, a rename and making a folder each check, as a write does, that
/// the held folder was not moved before they change anything: moved, they
/// answer `MissingParentDir` and nothing lands in the moved folder.
#[test]
fn an_append_a_rename_and_a_new_folder_into_a_moved_folder_change_nothing() {
    let moving = |scene: &Scene| {
        let (from, to) = (scene.dir().join("sheets"), scene.dir().join("moved"));
        on_land(move || std::fs::rename(from, to).expect("the rename succeeds"));
        scene.dir().join("moved")
    };

    let scene = Scene::new();
    let moved = moving(&scene);
    let appended = scene
        .root()
        .append(&scene.dir().join("sheets/j.jsonl"), b"x");
    assert!(
        matches!(appended, Err(ConfineError::MissingParentDir)),
        "{appended:?}"
    );
    assert_eq!(Scene::names(&moved), ["a.snxsch"]);

    let scene = Scene::new();
    let moved = moving(&scene);
    let renamed = scene
        .root()
        .rename(
            &scene.file(),
            &scene.dir().join("sheets/b.snxsch"),
            RenameLanding::Replace,
        )
        .map(drop);
    assert!(
        matches!(renamed, Err(ConfineError::MissingParentDir)),
        "{renamed:?}"
    );
    assert_eq!(Scene::names(&moved), ["a.snxsch"]);

    let scene = Scene::new();
    let moved = moving(&scene);
    let made = scene.root().create_folders(&scene.dir().join("sheets/new"));
    assert!(
        matches!(made, Err(ConfineError::MissingParentDir)),
        "{made:?}"
    );
    assert_eq!(Scene::names(&moved), ["a.snxsch"]);
}

/// A write cancelled right before it lands (its thread unwinds) leaves no
/// temporary file, for a replace and for a new file, and the old file as it
/// was.
#[test]
fn a_cancelled_write_leaves_no_temporary_file() {
    for landing in [Landing::Replace, Landing::New] {
        let scene = Scene::new();
        let target = match landing {
            Landing::New => scene.dir().join("sheets/new.snxsch"),
            _ => scene.file(),
        };
        let root = scene.root();
        on_land(|| panic!("cancelled"));

        let cancelled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            root.write(&target, b"new", landing, Links::Refuse)
        }));

        assert!(cancelled.is_err(), "the write was cancelled");
        assert_eq!(Scene::names(&scene.dir().join("sheets")), ["a.snxsch"]);
        assert_eq!(std::fs::read(scene.file()).expect("reads"), b"inside");
    }
}

/// Scenario 5: a new file is never there empty: right before it lands the
/// name is still free, and once landed it holds all its bytes; no temporary
/// file is left.
#[test]
fn a_new_file_is_never_seen_empty() {
    let scene = Scene::new();
    let target = scene.dir().join("sheets/new.snxsch");
    let seen = target.clone();
    on_land(move || assert!(absent(&seen), "the name is taken before the bytes land"));

    scene
        .root()
        .write(&target, b"all of it", Landing::New, Links::FollowInside)
        .expect("written");

    assert_eq!(
        std::fs::read(&target).expect("the file reads"),
        b"all of it"
    );
    assert_eq!(
        Scene::names(&scene.dir().join("sheets")),
        ["a.snxsch", "new.snxsch"]
    );
}

/// A replace keeps the file's permissions.
#[test]
fn a_replace_keeps_the_mode() {
    let scene = Scene::new();
    std::fs::set_permissions(scene.file(), std::fs::Permissions::from_mode(0o640))
        .expect("the mode is set");

    scene
        .root()
        .write(&scene.file(), b"x", Landing::Replace, Links::Refuse)
        .expect("written");

    let mode = std::fs::metadata(scene.file())
        .expect("the file stats")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o640);
}

/// A replace keeps the permission bits only: a setuid bit on the replaced
/// file is not carried onto the bytes the write made.
#[test]
fn a_replace_does_not_carry_the_setuid_bit() {
    let scene = Scene::new();
    std::fs::set_permissions(scene.file(), std::fs::Permissions::from_mode(0o4750))
        .expect("the mode is set");
    let before = std::fs::metadata(scene.file())
        .expect("the file stats")
        .permissions()
        .mode();
    assert_eq!(before & 0o7777, 0o4750, "the setuid bit took");

    scene
        .root()
        .write(&scene.file(), b"x", Landing::Replace, Links::Refuse)
        .expect("written");

    let mode = std::fs::metadata(scene.file())
        .expect("the file stats")
        .permissions()
        .mode();
    assert_eq!(mode & 0o7777, 0o750);
}

/// The modes of the temporary files in `folder` at this moment.
fn temp_modes(folder: &Path) -> Vec<u32> {
    let entries = std::fs::read_dir(folder)
        .and_then(Iterator::collect::<std::io::Result<Vec<_>>>)
        .expect("the folder lists");
    entries
        .iter()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .map(|entry| {
            entry
                .metadata()
                .map(|meta| meta.permissions().mode() & 0o7777)
        })
        .collect::<std::io::Result<_>>()
        .expect("each temporary file stats")
}

/// A write's temporary file is readable by its owner only from the moment
/// it exists, before any byte is in it, whatever mode the file lands with
/// (review of PR 3, finding 4).
#[test]
fn a_temporary_file_is_private_from_the_start() {
    for landing in [Landing::Replace, Landing::New] {
        let scene = Scene::new();
        std::fs::set_permissions(scene.file(), std::fs::Permissions::from_mode(0o644))
            .expect("the mode is set");
        let target = match landing {
            Landing::New => scene.dir().join("sheets/new.snxsch"),
            _ => scene.file(),
        };
        let folder = scene.dir().join("sheets");
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = std::rc::Rc::clone(&seen);
        TEMP_CREATED.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || *sink.borrow_mut() = temp_modes(&folder)));
        });

        scene
            .root()
            .write(&target, b"secret", landing, Links::Refuse)
            .expect("written");

        assert_eq!(*seen.borrow(), [0o600], "{landing:?}");
    }
}

/// A new file lands with the mode a plain create in its folder gives (the
/// umask and the folder's default ACL applied), not the private mode of its
/// temporary file.
#[test]
fn a_new_file_lands_with_the_default_mode() {
    let scene = Scene::new();
    let plain = scene.dir().join("sheets/plain.snxsch");
    std::fs::write(&plain, b"x").expect("the file is written");
    let default = std::fs::metadata(&plain)
        .expect("the file stats")
        .permissions()
        .mode()
        & 0o7777;
    let target = scene.dir().join("sheets/new.snxsch");

    scene
        .root()
        .write(&target, b"x", Landing::New, Links::Refuse)
        .expect("written");
    scene
        .root()
        .write(
            &scene.dir().join("sheets/replaced.snxsch"),
            b"x",
            Landing::Replace,
            Links::Refuse,
        )
        .expect("written");

    let mode = |path: PathBuf| {
        std::fs::metadata(path)
            .expect("the file stats")
            .permissions()
            .mode()
            & 0o7777
    };
    assert_eq!(mode(target), default);
    assert_eq!(mode(scene.dir().join("sheets/replaced.snxsch")), default);
}

#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[test]
fn a_fifo_is_refused_without_blocking() {
    let scene = Scene::new();
    let fifo = scene.dir().join("sheets/pipe.snxsch");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());

    let read = scene.root().read(&fifo, 1024);

    assert!(matches!(read, Err(ConfineError::NotAFile)), "{read:?}");
}

#[test]
fn a_name_with_a_nul_is_unsupported() {
    let scene = Scene::new();
    let name = std::ffi::OsStr::from_bytes(b"a\0b.snxsch");

    let write = scene.root().write(
        &scene.dir().join("sheets").join(name),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );

    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::UnsupportedName)),
        "{write:?}"
    );
}

/// A root moved up one level, with a new folder made at its old path, is
/// refused for reads and writes. The new folder's path has no link in it
/// and its parent is the bound root, so the resolved-path check and the
/// walk up to the root both pass it; only the check that the bound root is
/// still the folder at its path (`root_in_place`) refuses it.
#[test]
fn a_new_folder_at_the_root_path_is_refused() {
    let top = tempfile::tempdir().expect("a temp folder");
    let top = std::fs::canonicalize(top.path()).expect("the path resolves");
    let (x, stash) = (top.join("x"), top.join("stash"));
    let project = x.join("project");
    std::fs::create_dir_all(&project).expect("the folders are made");
    let root = Root::open(&project).expect("the root opens");
    // The root becomes `top/x`, holding the old `x` and a new `project`.
    std::fs::rename(&project, &stash).expect("the rename succeeds");
    std::fs::rename(&x, stash.join("x")).expect("the rename succeeds");
    std::fs::rename(&stash, &x).expect("the rename succeeds");
    std::fs::create_dir(&project).expect("the folder is made");
    std::fs::write(project.join("a.snxsch"), "decoy").expect("the file is written");

    let read = root.read(&project.join("a.snxsch"), 1024);
    let write = root.write(
        &project.join("a.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );

    assert!(matches!(read, Err(ConfineError::Outside)), "{read:?}");
    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{write:?}"
    );
    assert_eq!(
        std::fs::read(project.join("a.snxsch")).expect("the file reads"),
        b"decoy"
    );
}

/// A new file whose default mode cannot be given lands owner-only
/// (`0o600`), never wider, and the write says so with a typed warning
/// (decided 2026-12-17, Hakan: a new file whose permissions cannot be set
/// stays at `0o600`).
#[test]
fn a_new_file_whose_mode_cannot_be_given_lands_private_with_a_warning() {
    let scene = Scene::new();
    let file = scene.dir().join("sheets/b.snxsch");
    let root = scene.root();
    FAIL_PERMISSION_COPY.with(|fail| fail.set(Some(libc::EPERM)));

    let written = root
        .write(&file, b"new", Landing::New, Links::Refuse)
        .expect("the new file lands");

    assert!(
        matches!(written.warnings[..], [WriteWarning::LeftPrivate(_)]),
        "{:?}",
        written.warnings
    );
    assert_eq!(std::fs::read(&file).expect("the file reads"), b"new");
    let mode = std::fs::metadata(&file)
        .expect("the file stats")
        .permissions()
        .mode()
        & 0o7777;
    assert_eq!(
        mode & !0o600,
        0,
        "never wider than owner read-write: {mode:o}"
    );
}

/// A replace whose mode cannot be copied to the temporary file is refused,
/// and the old file keeps its bytes and its mode; no temporary file is left
/// (decided 2026-12-17, Hakan: a replace never falls back to the default
/// permissions).
#[test]
fn a_mode_that_cannot_be_copied_refuses_the_replace_and_keeps_the_old_file() {
    let scene = Scene::new();
    let file = scene.file();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640))
        .expect("the mode is set");
    let root = scene.root();
    FAIL_PERMISSION_COPY.with(|fail| fail.set(Some(libc::EPERM)));

    let write = root.write(&file, b"new", Landing::Replace, Links::Refuse);

    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::PermissionsNotKept(_))),
        "{write:?}"
    );
    assert_eq!(std::fs::read(&file).expect("the file reads"), b"inside");
    let mode = std::fs::metadata(&file)
        .expect("the file stats")
        .permissions()
        .mode()
        & 0o7777;
    assert_eq!(mode, 0o640);
    assert_eq!(Scene::names(&scene.dir().join("sheets")), ["a.snxsch"]);
}

/// Replace a file of mode `old` with a picked export where setting a mode
/// fails with `error`; the outcome, the bytes there and their mode.
fn replaced_where_a_mode_fails(error: i32, old: u32) -> (Result<Written, Unwritten>, Vec<u8>, u32) {
    let scene = Scene::new();
    let file = scene.file();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(old)).expect("the mode is set");
    FAIL_PERMISSION_COPY.with(|fail| fail.set(Some(error)));

    let landing = Landing::ReplaceWhereModesAreFixed;
    let written = scene.root().write(&file, b"new", landing, Links::Refuse);

    let meta = std::fs::metadata(&file).expect("the file stats");
    let mode = meta.permissions().mode() & 0o777;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).expect("readable");
    (written, std::fs::read(&file).expect("the file reads"), mode)
}

/// An export picked on a network mount that refuses `chmod` still replaces
/// the one there (maintainer decision, 2026-12-23).
#[test]
fn a_volume_that_sets_no_modes_still_takes_a_picked_replace() {
    let (written, bytes, mode) = replaced_where_a_mode_fails(libc::EPERM, 0o644);

    let written = written.expect("it lands");
    assert!(
        matches!(written.warnings[..], [WriteWarning::ModeNotKept(_)]),
        "{:?}",
        written.warnings
    );
    assert_eq!(bytes, b"new");
    assert_eq!(mode & !0o644, 0, "no wider than before: {mode:o}");
}

/// Data loss: a failure of the storage while the mode is set is not a volume
/// without modes, so the old file is kept.
#[test]
fn a_storage_error_on_the_mode_refuses_a_picked_replace() {
    let (written, bytes, mode) = replaced_where_a_mode_fails(libc::EIO, 0o644);

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::PermissionsNotKept(_))),
        "{written:?}"
    );
    assert_eq!((&bytes[..], mode), (&b"inside"[..], 0o644));
}

/// Where the new file would let anyone do more than the old one did, the
/// old one is kept.
#[test]
fn a_picked_replace_that_would_widen_the_mode_is_refused() {
    let (written, bytes, mode) = replaced_where_a_mode_fails(libc::EPERM, 0o200);

    assert!(
        matches!(written, Err(ref e) if e.cause.to_string().contains("open to more people")),
        "{written:?}"
    );
    assert_eq!((&bytes[..], mode), (&b"inside"[..], 0o200));
}

/// A link out of the root at a name being made is refused, not followed:
/// nothing is made where it points. A dangling link there leads nowhere the
/// root may name, so it is `Outside` (containment first), as on read and
/// write; a link swapped in while the name is made is `Link`.
#[test]
fn a_link_in_the_way_of_a_new_folder_is_refused() {
    let scene = Scene::new();
    let link = scene.dir().join("sheets/out");
    symlink(scene.outside.path(), &link).expect("the link is made");
    let dangling = scene.dir().join("sheets/dangling");
    let pointee = scene.outside.path().join("made");
    symlink(&pointee, &dangling).expect("the link is made");
    let root = scene.root();

    let through = root.create_folders(&link.join("inner"));
    let at = root.create_folders(&dangling.join("inner"));

    assert!(matches!(through, Err(ConfineError::Outside)), "{through:?}");
    assert!(matches!(at, Err(ConfineError::Outside)), "{at:?}");
    assert!(absent(&scene.outside.path().join("inner")));
    assert!(absent(&pointee));
}

/// An append never goes through a link at the name, and a file it creates
/// is readable by its owner only.
#[test]
fn an_append_refuses_a_link_and_creates_a_private_file() {
    let scene = Scene::new();
    let link = scene.dir().join("sheets/journal.jsonl");
    symlink(scene.file(), &link).expect("the link is made");
    let root = scene.root();
    let fresh = scene.dir().join("sheets/fresh.jsonl");

    let through = root.append(&link, b"planted");
    root.append(&fresh, b"x").expect("appended");

    assert!(matches!(through, Err(ConfineError::Link)), "{through:?}");
    assert_eq!(std::fs::read(scene.file()).expect("reads"), b"inside");
    let mode = std::fs::metadata(&fresh)
        .expect("the file stats")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// A rename moves a regular file only: a link at the source is refused.
#[test]
fn a_rename_refuses_a_link() {
    let scene = Scene::new();
    let link = scene.dir().join("sheets/alias.snxsch");
    symlink(scene.secret(), &link).expect("the link is made");
    let root = scene.root();

    let renamed = root
        .rename(
            &link,
            &scene.dir().join("sheets/b.snxsch"),
            RenameLanding::Replace,
        )
        .map(drop);

    assert!(matches!(renamed, Err(ConfineError::Link)), "{renamed:?}");
    assert!(absent(&scene.dir().join("sheets/b.snxsch")));
}

/// A folder the process may not enter: the permission is missing, not a
/// read-only file. Skipped as root, which enters any folder.
#[test]
fn a_folder_without_access_is_a_permission_needed() {
    // SAFETY: `geteuid` has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let scene = Scene::new();
    let folder = scene.dir().join("sheets");
    let root = scene.root();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000))
        .expect("the mode is set");

    let write = root.write(
        &folder.join("b.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755))
        .expect("the mode is set");

    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::PermissionNeeded(_))),
        "{write:?}"
    );
}

/// Set in the child run of the test below: the folder it appends in.
const APPEND_PAST_LIMIT: &str = "SIGNEX_TEST_APPEND_PAST_FILE_SIZE_LIMIT";
/// The child's exit code once its assertion held, so a filter that ran
/// nothing is not read as a pass.
const APPEND_CHILD_HELD: i32 = 42;

/// An append whose write fails after the file was opened (here past the
/// file size limit, `EFBIG`) is `WriteUnconfirmed`, not a refusal: bytes
/// may already be in the file. The limit is set in a child run of this
/// test binary, so no other test shares it.
#[test]
fn an_append_that_fails_after_its_write_began_is_unconfirmed() {
    if let Some(dir) = std::env::var_os(APPEND_PAST_LIMIT) {
        let journal = Path::new(&dir).join("j.jsonl");
        std::fs::write(&journal, b"").expect("the file is made");
        let root = Root::open(Path::new(&dir)).expect("the root opens");
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `limit` is a valid `rlimit` for both calls; ignoring
        // SIGXFSZ turns the signal into `EFBIG` from `write`.
        unsafe {
            assert_eq!(libc::getrlimit(libc::RLIMIT_FSIZE, &raw mut limit), 0);
            limit.rlim_cur = 4;
            assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &raw const limit), 0);
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        }

        let appended = root.append(&journal, b"a line past the limit\n");

        assert!(
            matches!(appended, Err(ConfineError::WriteUnconfirmed(_))),
            "{appended:?}"
        );
        std::process::exit(APPEND_CHILD_HELD);
    }
    let dir = tempfile::tempdir().expect("a temp folder");
    #[allow(
        clippy::disallowed_methods,
        reason = "the test runs itself in a child process to hold a file size limit"
    )]
    let child = std::process::Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "tests_unix::an_append_that_fails_after_its_write_began_is_unconfirmed",
            "--exact",
            "--nocapture",
        ])
        .env(APPEND_PAST_LIMIT, dir.path())
        .output()
        .expect("the child runs");

    assert_eq!(
        child.status.code(),
        Some(APPEND_CHILD_HELD),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
}
