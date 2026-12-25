//! The confined read and write on every platform, with nothing swapped, and
//! the outcome each gives. The scenarios shared with the app's frozen copy
//! are in `tests/shared/confine_scenarios.rs` at the repository root.

use std::path::Path;

use super::{
    ConfineError, ConfineKind, Landing, Links, RenameLanding, Root, is_plain_windows_name,
    keeps_file_ids, keeps_object_ids, opens_by_file_id, query_unsupported, reparse_is_a_link,
    volume_of,
};

/// Nothing is at `path`, a link there counted as something: one
/// `symlink_metadata`, which neither follows a link nor hides an error
/// other than not-found.
pub(crate) fn absent(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(_) => false,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => panic!("{} could not be checked: {error}", path.display()),
    }
}

/// The names in `folder`, in the order the folder lists them.
pub(crate) fn names_in(folder: &Path) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(folder)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.file_name()))
                .collect::<std::io::Result<_>>()
        })
        .expect("the folder lists")
}

fn root(dir: &tempfile::TempDir) -> Root {
    Root::open(dir.path()).expect("the root opens")
}

#[test]
fn a_missing_file_is_not_found_and_a_missing_folder_is_a_missing_parent() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let root = root(&dir);

    let read = root.read(&dir.path().join("gone.snxsch"), 1024);
    let write = root.write(
        &dir.path().join("gone/a.snxsch"),
        b"x",
        Landing::Replace,
        Links::FollowInside,
    );

    assert!(matches!(read, Err(ConfineError::NotFound)), "{read:?}");
    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::MissingParentDir)),
        "{write:?}"
    );
    assert!(absent(&dir.path().join("gone")), "no folder made");
}

#[test]
fn a_place_outside_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let outside = tempfile::tempdir().expect("a temp folder");
    std::fs::write(outside.path().join("secret.txt"), "secret").expect("the file is written");
    let root = root(&dir);

    let read = root.read(&outside.path().join("secret.txt"), 1024);
    let write = root.write(
        &outside.path().join("x.txt"),
        b"x",
        Landing::Replace,
        Links::FollowInside,
    );

    assert!(matches!(read, Err(ConfineError::Outside)), "{read:?}");
    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{write:?}"
    );
    assert!(absent(&outside.path().join("x.txt")));
}

#[test]
fn a_read_over_the_cap_is_too_large() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.bin");
    std::fs::write(&file, [7_u8; 10]).expect("the file is written");
    let root = root(&dir);

    assert_eq!(root.read(&file, 10).expect("fits"), vec![7; 10]);
    assert!(matches!(
        root.read(&file, 9),
        Err(ConfineError::TooLarge { max_bytes: 9 })
    ));
}

/// A cap reads in the largest binary unit that holds it exactly.
#[test]
fn a_too_large_refusal_names_its_cap_in_a_readable_unit() {
    let said = |max_bytes| ConfineError::TooLarge { max_bytes }.to_string();
    assert_eq!(said(1 << 30), "it is larger than 1 GiB");
    assert_eq!(said(3 << 20), "it is larger than 3 MiB");
    assert_eq!(said(1536), "it is larger than 1536 bytes");
    assert_eq!(said(9), "it is larger than 9 bytes");
}

#[test]
fn a_folder_at_the_name_is_not_a_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("a.snxsch")).expect("the folder is made");
    let root = root(&dir);

    let write = root.write(
        &dir.path().join("a.snxsch"),
        b"x",
        Landing::Replace,
        Links::FollowInside,
    );

    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::NotAFile)),
        "{write:?}"
    );
}

#[test]
fn a_read_only_file_is_refused_as_read_only() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.snxsch");
    std::fs::write(&file, "kept").expect("the file is written");
    let mut permissions = std::fs::metadata(&file)
        .expect("the file stats")
        .permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions).expect("the mode is set");
    let root = root(&dir);

    let write = root.write(&file, b"x", Landing::Replace, Links::FollowInside);

    assert!(
        matches!(write, Err(ref e) if matches!(e.cause, ConfineError::ReadOnly(_))),
        "{write:?}"
    );
    assert_eq!(std::fs::read(&file).expect("the file reads"), b"kept");
}

/// A new file that finds its name taken at the moment it lands (after the
/// check) is refused by the landing itself, which never replaces: the file
/// put there stays, and the temporary file goes.
#[test]
fn a_new_write_never_replaces_a_file_put_there_after_the_check() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("new.snxsch");
    let root = root(&dir);
    let planted = target.clone();
    crate::root::BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&planted, b"planted").expect("the file is written");
        }));
    });

    let written = root.write(&target, b"mine", Landing::New, Links::Refuse);

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::AlreadyExists)),
        "{written:?}"
    );
    assert_eq!(std::fs::read(&target).expect("reads"), b"planted");
    assert_eq!(
        names_in(dir.path()),
        ["new.snxsch"],
        "no temporary file left"
    );
}

#[test]
fn a_new_write_lands_once_and_leaves_no_temporary_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let target = dir.path().join("out.pdf");
    let root = root(&dir);

    root.write(&target, b"first", Landing::New, Links::Refuse)
        .expect("written");
    let again = root.write(&target, b"second", Landing::New, Links::Refuse);

    assert!(
        matches!(again, Err(ref e) if matches!(e.cause, ConfineError::AlreadyExists)),
        "{again:?}"
    );
    assert_eq!(std::fs::read(&target).expect("the file reads"), b"first");
    let names = names_in(dir.path());
    assert_eq!(names, ["out.pdf"], "no temporary file left");
}

/// #3443 review: only a name-surrogate reparse point is a link, so a
/// `OneDrive` placeholder or a deduplicated file is read.
#[test]
fn only_a_name_surrogate_reparse_point_is_a_link() {
    const SYMLINK: u32 = 0xA000_000C;
    const MOUNT_POINT: u32 = 0xA000_0003;
    const CLOUD_6: u32 = 0x9000_601A;
    const DEDUP: u32 = 0x8000_0013;
    const REPARSE_POINT: u32 = 0x400;
    assert!(reparse_is_a_link(REPARSE_POINT, SYMLINK));
    assert!(reparse_is_a_link(REPARSE_POINT, MOUNT_POINT));
    assert!(!reparse_is_a_link(REPARSE_POINT, CLOUD_6));
    assert!(!reparse_is_a_link(REPARSE_POINT, DEDUP));
    // Not a reparse point: the tag is not looked at.
    assert!(!reparse_is_a_link(0x20, SYMLINK));
}

/// A Windows root binds only where its file id names it for good: a volume
/// that opens files by id (NTFS, `ReFS`) and a real id. FAT and exFAT do not
/// say so, and a zero or invalid id never binds (decided 2026-12-17, Hakan:
/// a root is identified by volume serial and 128-bit file id).
#[test]
fn only_a_volume_with_stable_file_ids_binds_a_root() {
    /// `FILE_SUPPORTS_OPEN_BY_FILE_ID`.
    const OPEN_BY_FILE_ID: u32 = 0x0100_0000;
    /// What NTFS reports besides it (case-preserving, ACLs, hard links).
    const NTFS_REST: u32 = 0x0040_0000 | 0x8 | 0x2;
    let id = [7_u8; 16];
    assert!(keeps_file_ids(OPEN_BY_FILE_ID | NTFS_REST, &id));
    assert!(!keeps_file_ids(NTFS_REST, &id), "FAT, exFAT");
    assert!(!keeps_file_ids(OPEN_BY_FILE_ID, &[0; 16]));
    assert!(!keeps_file_ids(OPEN_BY_FILE_ID, &[0xFF; 16]));
}

/// The volume capability decides before any id is asked for, and an identity
/// query the volume does not support is no stable identity, never an IO
/// error (FAT; a share without `FileIdInfo` or a volume GUID).
#[test]
fn an_unsupported_identity_query_is_no_stable_identity() {
    assert!(opens_by_file_id(0x0100_0000));
    assert!(!opens_by_file_id(0x0040_000A));
    for unsupported in [1, 50, 87, 124] {
        assert!(query_unsupported(unsupported), "{unsupported}");
    }
    // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_NETNAME_DELETED.
    for other in [5, 32, 64] {
        assert!(!query_unsupported(other), "{other}");
    }
}

/// A macOS volume binds a root only when it says its object ids persist,
/// the bit both valid and set; not valid is not set.
#[test]
fn only_persistent_object_ids_valid_and_set_bind_on_macos() {
    assert!(keeps_object_ids(0b1, 0b1));
    assert!(!keeps_object_ids(0b1, 0b0), "FAT32, exFAT as measured");
    assert!(!keeps_object_ids(0b0, 0b1), "not valid");
    assert!(!keeps_object_ids(0b10, 0b10));
}

/// The volume GUID path is the `\\?\Volume{..}` part of a GUID final path;
/// a path without one has none.
#[test]
fn the_volume_guid_is_read_from_a_guid_final_path() {
    let guid = r"\\?\Volume{0c1d2e3f-0000-0000-0000-100000000000}";
    assert_eq!(volume_of(&format!(r"{guid}\Users\a\project")), Some(guid));
    assert_eq!(volume_of(guid), Some(guid));
    assert_eq!(volume_of(r"\\?\C:\Users\a"), None);
    assert_eq!(volume_of(r"\\?\Volume{unterminated\x"), None);
}

/// The Windows names taken literally under `\\?\` that are not plain file
/// names: a stream, a device (any case, with or without an extension, with
/// spaces before the dot), a trailing dot or space, a reserved character.
#[test]
fn only_a_plain_windows_name_passes() {
    for plain in [
        "a.snxsch",
        "CONFIG.txt",
        "console",
        "COM10",
        "LPT00",
        "CONIN",
        "CONOUT$1",
        "LPT",
        "nul1",
        ".hidden",
    ] {
        assert!(is_plain_windows_name(plain), "{plain}");
    }
    for refused in [
        "a.snxsch:x",
        "a.snxsch::$DATA",
        "CON",
        "con.snxsch",
        "Nul.tar.gz",
        "AUX ",
        "prn .txt",
        "COM1",
        "com9.log",
        "LPT3.snxsch",
        "COM¹",
        "com².txt",
        "LPT³",
        "lpt¹.log",
        "COM0",
        "lpt0.txt",
        "CONIN$",
        "conout$.log",
        "a.snxsch.",
        "a.snxsch ",
        "a?b",
        "a\u{1}b",
    ] {
        assert!(!is_plain_windows_name(refused), "{refused:?}");
    }
}

/// Reading a folder answers `NotAFile` on every platform.
#[test]
fn reading_a_folder_is_not_a_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("sheets")).expect("the folder is made");
    let root = root(&dir);

    let read = root.read(&dir.path().join("sheets"), 64);
    let head = root.read_head(&dir.path().join("sheets"), 64);

    assert!(matches!(read, Err(ConfineError::NotAFile)), "{read:?}");
    assert!(matches!(head, Err(ConfineError::NotAFile)), "{head:?}");
}

#[test]
fn a_head_read_cuts_a_longer_file_and_keeps_a_shorter_one() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let file = dir.path().join("a.log");
    std::fs::write(&file, b"0123456789").expect("the file is written");
    let root = root(&dir);

    assert_eq!(root.read_head(&file, 4).expect("read"), b"0123");
    assert_eq!(root.read_head(&file, 64).expect("read"), b"0123456789");
    let outside = tempfile::tempdir().expect("a temp folder");
    std::fs::write(outside.path().join("b.log"), b"x").expect("the file is written");
    let refused = root.read_head(&outside.path().join("b.log"), 4);
    assert!(matches!(refused, Err(ConfineError::Outside)), "{refused:?}");
}

#[test]
fn folders_are_made_beneath_the_root_and_kept_when_there() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let deep = dir.path().join("a/b/c");
    let root = root(&dir);

    root.create_folders(&deep).expect("made");
    root.create_folders(&deep).expect("kept");
    root.write(&deep.join("x.snxsch"), b"x", Landing::New, Links::Refuse)
        .expect("written into the new folder");

    assert!(std::fs::metadata(&deep).expect("the folder stats").is_dir());
}

#[test]
fn folders_outside_the_root_or_past_a_parent_name_are_not_made() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let outside = tempfile::tempdir().expect("a temp folder");
    let root = root(&dir);

    let out = root.create_folders(&outside.path().join("made"));
    let up = root.create_folders(&dir.path().join("new/../../escape"));

    assert!(matches!(out, Err(ConfineError::Outside)), "{out:?}");
    assert!(matches!(up, Err(ConfineError::UnsupportedName)), "{up:?}");
    assert!(absent(&outside.path().join("made")));
    assert!(absent(&dir.path().join("new")));
}

/// A parent name (`..`) is refused as `UnsupportedName` whatever the parts
/// before it are, decided on the path itself before anything is resolved:
/// when the part before `..` exists, resolving `sub/../..` would already
/// lead out of the root, which Windows does for every path (it folds `..`
/// away before the file system is asked), so the answer must not depend on
/// it. Nothing is made, inside or outside.
#[test]
fn a_parent_name_is_unsupported_even_after_a_folder_that_exists() {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    std::fs::create_dir_all(project.join("sub")).expect("the folders are made");
    let root = Root::open(&project).expect("the root opens");

    let up = root.create_folders(&project.join("sub/../../escape"));
    let inside = root.create_folders(&project.join("sub/../made"));

    assert!(matches!(up, Err(ConfineError::UnsupportedName)), "{up:?}");
    assert!(
        matches!(inside, Err(ConfineError::UnsupportedName)),
        "{inside:?}"
    );
    assert!(absent(&base.path().join("escape")));
    assert!(absent(&project.join("made")));
    assert!(absent(&project.join("escape")));
}

#[test]
fn a_file_in_the_way_of_a_folder_is_not_a_folder() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::write(dir.path().join("a"), b"x").expect("the file is written");
    let root = root(&dir);

    let made = root.create_folders(&dir.path().join("a/b"));

    assert!(made.is_err(), "{made:?}");
    assert_eq!(std::fs::read(dir.path().join("a")).expect("reads"), b"x");
}

#[test]
fn a_sub_root_is_the_folder_inside_and_confines_to_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let kept = dir.path().join("kept");
    std::fs::create_dir(&kept).expect("the folder is made");
    std::fs::write(dir.path().join("beside.snxsch"), b"beside").expect("the file is written");
    let root = root(&dir);

    let sub = root.sub_root(&kept).expect("opened");

    assert!(sub.is_same_folder(&Root::open(&kept).expect("the root opens")));
    assert!(!sub.is_same_folder(&root));
    sub.write(&kept.join("a.snxsch"), b"x", Landing::New, Links::Refuse)
        .expect("written inside");
    let beside = sub.read(&dir.path().join("beside.snxsch"), 64);
    assert!(matches!(beside, Err(ConfineError::Outside)), "{beside:?}");
}

#[test]
fn a_sub_root_outside_or_missing_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let outside = tempfile::tempdir().expect("a temp folder");
    let root = root(&dir);

    let out = root.sub_root(outside.path()).map(drop);
    let gone = root.sub_root(&dir.path().join("gone")).map(drop);

    assert!(matches!(out, Err(ConfineError::Outside)), "{out:?}");
    assert!(
        matches!(gone, Err(ConfineError::MissingParentDir)),
        "{gone:?}"
    );
}

/// The same folder renamed is still the same folder; another folder made
/// at its old path is not.
#[test]
fn a_renamed_folder_is_the_same_folder_and_a_new_one_at_its_path_is_not() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    let bound = Root::open(&old).expect("the root opens");

    std::fs::rename(&old, &new).expect("the rename succeeds");
    std::fs::create_dir(&old).expect("the folder is made");

    assert!(bound.is_same_folder(&Root::open(&new).expect("the root opens")));
    assert!(!bound.is_same_folder(&Root::open(&old).expect("the root opens")));
}

#[test]
fn an_append_creates_the_file_and_adds_to_it() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let journal = dir.path().join("journal.jsonl");
    let root = root(&dir);

    root.append(&journal, b"one\n").expect("appended");
    root.append(&journal, b"two\n").expect("appended");

    assert_eq!(std::fs::read(&journal).expect("reads"), b"one\ntwo\n");
}

#[test]
fn an_append_outside_or_into_a_missing_folder_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let outside = tempfile::tempdir().expect("a temp folder");
    let root = root(&dir);

    let out = root.append(&outside.path().join("j.jsonl"), b"x");
    let gone = root.append(&dir.path().join("gone/j.jsonl"), b"x");
    std::fs::create_dir(dir.path().join("d.jsonl")).expect("the folder is made");
    let folder = root.append(&dir.path().join("d.jsonl"), b"x");

    assert!(matches!(out, Err(ConfineError::Outside)), "{out:?}");
    assert!(
        matches!(gone, Err(ConfineError::MissingParentDir)),
        "{gone:?}"
    );
    assert!(matches!(folder, Err(ConfineError::NotAFile)), "{folder:?}");
    assert!(absent(&outside.path().join("j.jsonl")));
}

/// A file with a second name, a hard link to a file outside the root, is
/// not appended to (as the app's journals refuse one).
#[test]
fn an_append_refuses_a_hard_linked_file() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let outside = tempfile::tempdir().expect("a temp folder");
    let kept = outside.path().join("kept.jsonl");
    std::fs::write(&kept, b"kept").expect("the file is written");
    let journal = dir.path().join("j.jsonl");
    std::fs::hard_link(&kept, &journal).expect("the hard link is made");
    let root = root(&dir);

    let appended = root.append(&journal, b"planted");

    assert!(matches!(appended, Err(ConfineError::Link)), "{appended:?}");
    assert_eq!(std::fs::read(&kept).expect("reads"), b"kept");
}

#[test]
fn a_rename_inside_moves_the_file_and_replaces_one_there() {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("old")).expect("the folder is made");
    let (from, to) = (dir.path().join("j.jsonl"), dir.path().join("old/j.1.jsonl"));
    std::fs::write(&from, b"new").expect("the file is written");
    std::fs::write(&to, b"older").expect("the file is written");
    let root = root(&dir);

    root.rename(&from, &to, RenameLanding::Replace)
        .expect("renamed");

    assert!(absent(&from));
    assert_eq!(std::fs::read(&to).expect("reads"), b"new");
}

/// A rename refuses a read-only file at its target, as a write does, and
/// keeps both files.
#[test]
fn a_rename_refuses_a_read_only_target() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (from, to) = (dir.path().join("j.jsonl"), dir.path().join("j.1.jsonl"));
    std::fs::write(&from, b"new").expect("the file is written");
    std::fs::write(&to, b"kept").expect("the file is written");
    let mut permissions = std::fs::metadata(&to).expect("stats").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&to, permissions).expect("the mode is set");
    let root = root(&dir);

    let renamed = root.rename(&from, &to, RenameLanding::Replace).map(drop);

    assert!(
        matches!(renamed, Err(ConfineError::ReadOnly(_))),
        "{renamed:?}"
    );
    assert_eq!(std::fs::read(&to).expect("reads"), b"kept");
    assert_eq!(std::fs::read(&from).expect("reads"), b"new");
}

/// A rename that does not replace keeps that promise itself, past the
/// check: a file put at the target after the names were checked, right
/// before the platform's rename, is refused (`AlreadyExists`) and stays, and
/// the source stays where it was. The platform's exclusive rename
/// (`renameat2`, `renameatx_np`, a no-replace `FileRenameInfo`) holds this,
/// and where there is none (musl, the BSDs) the hard link that stands in.
#[test]
fn a_rename_without_replacing_never_replaces_a_file_put_there_after_the_check() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (from, to) = (dir.path().join("j.jsonl"), dir.path().join("j.1.jsonl"));
    std::fs::write(&from, b"journal").expect("the file is written");
    let root = root(&dir);
    let planted = to.clone();
    crate::root::BEFORE_RENAME.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&planted, b"planted").expect("the file is written");
        }));
    });

    let renamed = root.rename(&from, &to, RenameLanding::NoReplace).map(drop);

    assert_eq!(
        renamed.as_ref().map_err(ConfineError::kind),
        Err(ConfineKind::AlreadyExists),
        "{renamed:?}"
    );
    assert_eq!(std::fs::read(&to).expect("reads"), b"planted");
    assert_eq!(std::fs::read(&from).expect("reads"), b"journal");
}

/// A rename that does not replace lands where nothing is and refuses a
/// file at its target, leaving both as they were.
#[test]
fn a_rename_without_replacing_lands_only_where_nothing_is() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (from, to) = (dir.path().join("j.jsonl"), dir.path().join("j.1.jsonl"));
    std::fs::write(&from, b"new").expect("the file is written");
    std::fs::write(&to, b"kept").expect("the file is written");
    let root = root(&dir);
    let free = dir.path().join("j.2.jsonl");

    let refused = root.rename(&from, &to, RenameLanding::NoReplace).map(drop);
    root.rename(&from, &free, RenameLanding::NoReplace)
        .expect("renamed where nothing is");

    assert!(
        matches!(refused, Err(ConfineError::AlreadyExists)),
        "{refused:?}"
    );
    assert_eq!(std::fs::read(&to).expect("reads"), b"kept");
    assert_eq!(std::fs::read(&free).expect("reads"), b"new");
    assert!(absent(&from));
}

/// Another file, a second hard link included, is not a respelling, whatever
/// its name; another case of one name is, where the folder folds case.
#[test]
fn only_another_spelling_of_one_entry_is_a_respelling() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let from = dir.path().join("Power.snxsch");
    std::fs::write(&from, b"sheet").expect("the file is written");
    std::fs::write(dir.path().join("other.snxsch"), b"sheet").expect("the file is written");
    std::fs::hard_link(&from, dir.path().join("twin.snxsch")).expect("the hard link is made");
    let lower = dir.path().join("power.snxsch");
    let folds = !absent(&lower);
    let root = root(&dir);
    let respelled = |name: &str| root.is_respelled(&from, &dir.path().join(name));

    assert!(matches!(respelled("other.snxsch"), Ok(false)));
    assert!(matches!(respelled("twin.snxsch"), Ok(false)));
    if folds {
        assert!(matches!(respelled("power.snxsch"), Ok(true)));
    } else {
        assert!(matches!(
            respelled("power.snxsch"),
            Err(ConfineError::NotFound)
        ));
    }
}

#[test]
fn a_rename_out_of_the_root_or_of_nothing_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let outside = tempfile::tempdir().expect("a temp folder");
    let from = dir.path().join("j.jsonl");
    std::fs::write(&from, b"kept").expect("the file is written");
    let root = root(&dir);

    let out = root
        .rename(
            &from,
            &outside.path().join("j.jsonl"),
            RenameLanding::Replace,
        )
        .map(drop);
    let nothing = root
        .rename(
            &dir.path().join("gone.jsonl"),
            &dir.path().join("x"),
            RenameLanding::Replace,
        )
        .map(drop);
    let into = root
        .rename(&outside.path().join("x"), &from, RenameLanding::Replace)
        .map(drop);

    assert!(matches!(out, Err(ConfineError::Outside)), "{out:?}");
    assert!(
        matches!(nothing, Err(ConfineError::NotFound)),
        "{nothing:?}"
    );
    assert!(matches!(into, Err(ConfineError::Outside)), "{into:?}");
    assert_eq!(std::fs::read(&from).expect("reads"), b"kept");
    assert!(absent(&outside.path().join("j.jsonl")));
}
