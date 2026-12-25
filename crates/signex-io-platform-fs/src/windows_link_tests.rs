//! Windows, with real links (review of PR #4041, items 1, 2, 5 and 7):
//! junctions made with `mklink /J`, an empty held folder turned into a
//! junction in place (`FSCTL_SET_REPARSE_POINT`), a file link, a DACL moved
//! in from another folder and a short 8.3 name. Run in the Windows CI shard.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::AsRawHandle as _;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, GetFileSecurityW, SetFileSecurityW};
use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
use windows_sys::Win32::System::IO::DeviceIoControl;

use crate::icacls_lines::file_access;
use crate::root::{BEFORE_HOLD, BEFORE_LAND, BEFORE_RENAME};
use crate::tests::{absent, names_in};
use crate::tests_windows::acl_of;
use crate::{ConfineError, Landing, Links, RenameLanding, Root};

/// `mklink /J link target`: a junction at `link` to the folder `target`.
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a junction with mklink"
)]
fn junction(link: &Path, target: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("cmd runs");
    assert!(made.status.success(), "mklink /J {}", link.display());
}

/// Turn the existing empty folder `folder` into a junction to `target` in
/// place (`FSCTL_SET_REPARSE_POINT`, a mount-point reparse buffer), as
/// another process can while the folder is held.
fn junction_in_place(folder: &Path, target: &Path) {
    /// `FSCTL_SET_REPARSE_POINT`.
    const SET_REPARSE_POINT: u32 = 0x0009_00A4;
    /// `IO_REPARSE_TAG_MOUNT_POINT`.
    const MOUNT_POINT: u32 = 0xA000_0003;
    let plain = target
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned();
    let substitute: Vec<u16> = OsStr::new(&format!(r"\??\{plain}")).encode_wide().collect();
    let print: Vec<u16> = OsStr::new(&plain).encode_wide().collect();
    let (sub_bytes, print_bytes) = (substitute.len() * 2, print.len() * 2);
    let mut data: Vec<u8> = Vec::new();
    let length = |n: usize| u16::try_from(n).expect("a short path").to_le_bytes();
    data.extend_from_slice(&length(0));
    data.extend_from_slice(&length(sub_bytes));
    data.extend_from_slice(&length(sub_bytes + 2));
    data.extend_from_slice(&length(print_bytes));
    for unit in substitute
        .iter()
        .chain([&0])
        .chain(print.iter())
        .chain([&0])
    {
        data.extend_from_slice(&unit.to_le_bytes());
    }
    let mut buffer = Vec::new();
    buffer.extend_from_slice(&MOUNT_POINT.to_le_bytes());
    buffer.extend_from_slice(&length(data.len()));
    buffer.extend_from_slice(&[0, 0]);
    buffer.extend_from_slice(&data);
    let handle = std::fs::OpenOptions::new()
        .write(true)
        .share_mode(0x7)
        .custom_flags(0x0200_0000 | 0x0020_0000)
        .open(folder)
        .expect("the folder opens for its reparse point");
    let mut returned = 0_u32;
    // SAFETY: the handle is open and `buffer` holds a whole reparse buffer.
    let done = unsafe {
        DeviceIoControl(
            handle.as_raw_handle() as HANDLE,
            SET_REPARSE_POINT,
            buffer.as_ptr().cast(),
            u32::try_from(buffer.len()).expect("a short buffer"),
            std::ptr::null_mut(),
            0,
            &raw mut returned,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(done, 0, "{}", std::io::Error::last_os_error());
}

/// A project root with `sub` and `other` inside, and a folder outside it
/// holding `a.snxsch` (`secret`).
fn scene() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let base = tempfile::tempdir().expect("a temp folder");
    let project = base.path().join("project");
    let outside = base.path().join("outside");
    for folder in [project.join("sub"), project.join("other"), outside.clone()] {
        std::fs::create_dir_all(folder).expect("the folders are made");
    }
    std::fs::write(outside.join("a.snxsch"), b"secret").expect("the file is written");
    (base, project, outside)
}

/// Caner's scenario 1: the folder is swapped for a junction into the root
/// before the hold, and the junction is pointed outside before the landing.
/// The hold refuses a folder that is not the one asked for, so nothing
/// lands, inside or outside, and the file outside is not replaced.
#[test]
fn a_junction_swapped_before_the_hold_and_repointed_outside_lands_nothing() {
    let (_base, project, outside) = scene();
    let root = Root::open(&project).expect("the root opens");
    let (sub, other, away) = (project.join("sub"), project.join("other"), outside.clone());
    BEFORE_HOLD.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::remove_dir(&sub).expect("the folder is removed");
            junction(&sub, &other);
        }));
    });
    let sub = project.join("sub");
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || {
            std::fs::remove_dir(&sub).expect("the junction is removed");
            junction(&sub, &away);
        }));
    });

    let written = root.write(
        &project.join("sub/a.snxsch"),
        b"planted",
        Landing::Replace,
        Links::Refuse,
    );
    BEFORE_LAND.with(|slot| slot.borrow_mut().take());

    assert!(written.is_err(), "{written:?}");
    assert_eq!(
        std::fs::read(outside.join("a.snxsch")).expect("reads"),
        b"secret"
    );
    assert_eq!(names_in(&outside), ["a.snxsch"]);
    assert!(absent(&project.join("other/a.snxsch")));
}

/// Caner's scenario 2, for a rename: the held empty target folder is turned
/// into a junction to a folder outside right before the rename. The rename
/// is made relative to the held folder, so no file outside is replaced and
/// none appears there.
#[test]
fn a_held_target_folder_turned_into_a_junction_gets_no_rename_outside() {
    let (_base, project, outside) = scene();
    std::fs::write(project.join("other/a.snxsch"), b"mine").expect("the file is written");
    let root = Root::open(&project).expect("the root opens");
    let (sub, away) = (project.join("sub"), outside.clone());
    BEFORE_RENAME.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || junction_in_place(&sub, &away)));
    });

    let _renamed = root.rename(
        &project.join("other/a.snxsch"),
        &project.join("sub/a.snxsch"),
        RenameLanding::Replace,
    );

    assert_eq!(
        std::fs::read(outside.join("a.snxsch")).expect("reads"),
        b"secret"
    );
    assert_eq!(names_in(&outside), ["a.snxsch"]);
}

/// Scenario 2 for an append: the held empty folder is turned into a junction
/// to a folder outside once it is held. The file is opened relative to the
/// held folder, so nothing outside is created or changed.
#[test]
fn a_held_folder_turned_into_a_junction_gets_no_append_outside() {
    let (_base, project, outside) = scene();
    let root = Root::open(&project).expect("the root opens");
    let (sub, away) = (project.join("sub"), outside.clone());
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || junction_in_place(&sub, &away)));
    });

    let _appended = root.append(&project.join("sub/a.snxsch"), b"planted");
    let _new = root.append(&project.join("sub/b.snxsch"), b"planted");

    assert_eq!(
        std::fs::read(outside.join("a.snxsch")).expect("reads"),
        b"secret"
    );
    assert_eq!(names_in(&outside), ["a.snxsch"]);
}

/// Scenario 2 for making folders: the held empty folder is turned into a
/// junction to a folder outside once it is held; no folder appears outside.
#[test]
fn a_held_folder_turned_into_a_junction_gets_no_folder_outside() {
    let (_base, project, outside) = scene();
    let root = Root::open(&project).expect("the root opens");
    let (sub, away) = (project.join("sub"), outside.clone());
    BEFORE_LAND.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move || junction_in_place(&sub, &away)));
    });

    let _made = root.create_folders(&project.join("sub/new"));

    assert!(absent(&outside.join("new")));
    assert_eq!(names_in(&outside), ["a.snxsch"]);
}

/// Item 7: a junction at the name is refused by a write that refuses links,
/// and nothing lands where it points.
#[test]
fn a_junction_at_the_name_is_refused() {
    let (_base, project, outside) = scene();
    junction(&project.join("link"), &outside);
    let root = Root::open(&project).expect("the root opens");

    let written = root.write(&project.join("link"), b"x", Landing::Replace, Links::Refuse);
    let read = root.read(&project.join("link"), 64);

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::Link)),
        "{written:?}"
    );
    assert!(read.is_err(), "{read:?}");
    assert_eq!(names_in(&outside), ["a.snxsch"]);
}

/// Item 7: a file link that stays inside the root is written through, in
/// place, and kept; a junction into the root is followed for a path through
/// it.
#[test]
fn a_link_that_stays_inside_is_followed() {
    let (_base, project, _outside) = scene();
    std::fs::write(project.join("other/a.snxsch"), b"old").expect("the file is written");
    std::os::windows::fs::symlink_file(
        project.join("other/a.snxsch"),
        project.join("alias.snxsch"),
    )
    .expect("the file link is made");
    junction(&project.join("inner"), &project.join("other"));
    let root = Root::open(&project).expect("the root opens");

    root.write(
        &project.join("alias.snxsch"),
        b"through",
        Landing::Replace,
        Links::FollowInside,
    )
    .expect("written through the link");
    let read = root
        .read(&project.join("inner/a.snxsch"), 64)
        .expect("read through");

    assert_eq!(read, b"through");
    assert!(
        std::fs::symlink_metadata(project.join("alias.snxsch"))
            .expect("the link stats")
            .file_type()
            .is_symlink()
    );
}

/// Item 7: a root replaced by a junction (to a folder outside) after it was
/// bound is refused, and nothing lands outside.
#[test]
fn a_root_replaced_by_a_junction_is_refused() {
    let (base, project, outside) = scene();
    let root = Root::open(&project).expect("the root opens");
    std::fs::rename(&project, base.path().join("moved")).expect("the root renames");
    junction(&project, &outside);

    let written = root.write(
        &project.join("b.snxsch"),
        b"x",
        Landing::Replace,
        Links::Refuse,
    );

    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::Outside)),
        "{written:?}"
    );
    assert_eq!(names_in(&outside), ["a.snxsch"]);
}

/// The self-relative security descriptor of `path`, its DACL only, as bytes
/// (kept in `u64`s for the descriptor's alignment).
fn file_security(path: &Path) -> Vec<u64> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut needed = 0_u32;
    // SAFETY: `wide` is NUL-terminated; a null buffer of length 0 asks only
    // for the size, written to `needed`.
    unsafe {
        GetFileSecurityW(
            wide.as_ptr(),
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &raw mut needed,
        )
    };
    assert!(needed > 0, "the descriptor size of {}", path.display());
    let mut buffer = vec![0_u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buffer` is writable for at least `needed` bytes.
    let read = unsafe {
        GetFileSecurityW(
            wide.as_ptr(),
            DACL_SECURITY_INFORMATION,
            buffer.as_mut_ptr().cast(),
            needed,
            &raw mut needed,
        )
    };
    assert_ne!(read, 0, "the descriptor of {}", path.display());
    buffer
}

/// Write the DACL of `descriptor` (from `file_security`) to `path` as is:
/// `SetFileSecurityW` works out no inheritance, so entries marked inherited
/// stay as they are.
fn set_file_security(path: &Path, descriptor: &[u64]) {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and `descriptor` holds a valid
    // self-relative descriptor read by `file_security`.
    let done = unsafe {
        SetFileSecurityW(
            wide.as_ptr(),
            DACL_SECURITY_INFORMATION,
            descriptor.as_ptr().cast_mut().cast(),
        )
    };
    assert_ne!(done, 0, "the DACL is written to {}", path.display());
}

/// Item 5: a file in a folder with a DACL kept from a private folder, its
/// entries marked inherited; a save would work them out again from the new
/// folder and widen who may read it, so it is refused and the old file
/// stays. The DACL is written back as is after the move, so the premise
/// holds whatever the move did.
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a private folder with icacls"
)]
#[test]
fn a_save_that_would_change_the_dacl_is_refused() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (private, shared) = (base.path().join("private"), base.path().join("shared"));
    std::fs::create_dir_all(&private).expect("the folder is made");
    std::fs::create_dir_all(&shared).expect("the folder is made");
    let user = std::env::var("USERNAME").expect("a user name");
    let made_private = std::process::Command::new("icacls")
        .arg(&private)
        .args(["/inheritance:r", "/grant:r"])
        .arg(format!("{user}:(OI)(CI)F"))
        .output()
        .expect("icacls runs");
    assert!(made_private.status.success(), "the folder is made private");
    // The runner's temporary tree also grants SYSTEM and Administrators
    // explicitly, which `/inheritance:r` keeps: removed by SID.
    let only_user = std::process::Command::new("icacls")
        .arg(&private)
        .args(["/remove:g", "*S-1-5-18", "*S-1-5-32-544"])
        .output()
        .expect("icacls runs");
    assert!(
        only_user.status.success(),
        "SYSTEM and Administrators removed"
    );
    std::fs::write(private.join("a.snxsch"), b"old").expect("the file is written");
    let in_private = acl_of(&private.join("a.snxsch"));
    let private_access = file_access(&in_private);
    let principals: Vec<&String> = private_access.keys().collect();
    assert!(
        principals.len() == 1 && principals[0].to_lowercase().ends_with(&user.to_lowercase()),
        "only the user is granted in private:\n{in_private}\nfolder:\n{}",
        acl_of(&private)
    );
    let descriptor = file_security(&private.join("a.snxsch"));
    std::fs::rename(private.join("a.snxsch"), shared.join("a.snxsch")).expect("the file moves");
    let after_move = acl_of(&shared.join("a.snxsch"));
    // Whatever the move did to it, the file carries the private folder's
    // DACL as it had it there, its entries still marked inherited: written
    // back as is (`SetFileSecurityW` works out no inheritance).
    set_file_security(&shared.join("a.snxsch"), &descriptor);
    // The premise: that DACL is narrower than what a file made in `shared`
    // gets, so working its inherited entries out again would widen it.
    let plain = shared.join("plain.snxsch");
    std::fs::write(&plain, b"plain").expect("the file is written");
    let (moved, made_here, folder) = (
        acl_of(&shared.join("a.snxsch")),
        acl_of(&plain),
        acl_of(&shared),
    );
    std::fs::remove_file(&plain).expect("the file is removed");
    let diagnostics = format!(
        "in private:\n{in_private}\nright after the move:\n{after_move}\n\
         written back:\n{moved}\na file made in shared:\n{made_here}\nthe shared folder:\n{folder}"
    );
    // Compared by access (who gets which rights), not by icacls' form: the
    // written-back file grants strictly less than a file made in `shared`,
    // a SID missing, so working its entries out again there would widen it.
    let (moved_access, here_access) = (file_access(&moved), file_access(&made_here));
    assert_eq!(
        moved_access, private_access,
        "the private DACL is back:\n{diagnostics}"
    );
    assert!(
        moved_access.keys().all(|who| here_access.contains_key(who))
            && moved_access.len() < here_access.len(),
        "the private DACL grants less than shared's:\n{diagnostics}"
    );
    let root = Root::open(&shared).expect("the root opens");

    let written = root.write(
        &shared.join("a.snxsch"),
        b"new",
        Landing::Replace,
        Links::Refuse,
    );

    let after = acl_of(&shared.join("a.snxsch"));
    assert!(
        matches!(written, Err(ref e) if matches!(e.cause, ConfineError::PermissionsNotKept(_))),
        "{written:?}\nafter the write:\n{after}\n{diagnostics}"
    );
    assert_eq!(
        std::fs::read(shared.join("a.snxsch")).expect("reads"),
        b"old"
    );
    assert_eq!(names_in(&shared), ["a.snxsch"]);
}

/// The short 8.3 name of `path`, when the volume made one.
fn short_name(path: &Path) -> Option<std::ffi::OsString> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = vec![0_u16; 1024];
    // SAFETY: `wide` is a NUL-terminated name and `buffer` is writable for
    // its length.
    let length = unsafe {
        GetShortPathNameW(
            wide.as_ptr(),
            buffer.as_mut_ptr(),
            u32::try_from(buffer.len()).expect("a short buffer"),
        )
    };
    let length = usize::try_from(length)
        .ok()
        .filter(|n| *n > 0 && *n < buffer.len())?;
    let short = PathBuf::from(String::from_utf16_lossy(&buffer[..length]));
    short.file_name().map(OsStr::to_os_string)
}

/// A save through a short 8.3 name replaces the file under its long name,
/// which is kept. Where the volume makes no short names, there is nothing
/// to save through and the test says so.
#[test]
fn a_save_through_a_short_name_keeps_the_long_name() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let long = dir.path().join("a long document name.snxsch");
    std::fs::write(&long, b"old").expect("the file is written");
    let Some(short) = short_name(&long).filter(|short| short != "a long document name.snxsch")
    else {
        eprintln!("this volume makes no 8.3 names; nothing to check");
        return;
    };
    let root = Root::open(dir.path()).expect("the root opens");

    root.write(
        &dir.path().join(&short),
        b"new",
        Landing::Replace,
        Links::Refuse,
    )
    .expect("written");

    assert_eq!(std::fs::read(&long).expect("reads"), b"new");
    assert_eq!(names_in(dir.path()), ["a long document name.snxsch"]);
}

/// A junction at `.signex`, to a folder that holds a journal, is refused as
/// the folder and the journal behind it is never read.
#[test]
fn a_journal_read_refuses_a_junction_at_its_folder() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let other = tempfile::tempdir().expect("a temp dir");
    std::fs::write(other.path().join("j.jsonl"), b"decoy\n").expect("written");
    junction(&dir.path().join(".signex"), other.path());
    let root = Root::open(dir.path()).expect("the root opens");

    let refusal = root
        .read_own_in(OsStr::new(".signex"), OsStr::new("j.jsonl"), 1024)
        .expect_err("a junction is refused");

    assert!(
        matches!(refusal, (crate::OwnName::Folder, ConfineError::Link)),
        "{refusal:?}"
    );
}
