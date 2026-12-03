//! The grants on a real folder's access list (Windows; no runtime
//! needed). Review of #3215, items 8 and 10.

use std::path::{Path, PathBuf};

use windows_sys::Win32::Security::{INHERIT_ONLY_ACE, SUB_CONTAINERS_AND_OBJECTS_INHERIT};
use windows_sys::Win32::Storage::FileSystem::DELETE;

use super::*;
use crate::confine::container::container_name;

/// A resolved folder of its own, and the SID of a container named for it.
fn folder() -> (tempfile::TempDir, PathBuf, Sid) {
    let dir = tempfile::tempdir().unwrap();
    let path = std::fs::canonicalize(dir.path()).unwrap();
    let sid = Sid::derive(&container_name(&path, None)).unwrap();
    (dir, path, sid)
}

fn read(path: &Path) -> Dacl {
    Dacl::read(&wide(path.as_os_str())).unwrap()
}

fn grant(path: &Path, access: Access) -> Grant {
    Grant {
        path: path.to_path_buf(),
        access,
    }
}

/// Item 8: the cell folder's own entry can change and empty it but not
/// delete it; `DELETE` is only on the inherit-only entry, for what is
/// under it.
#[test]
fn a_write_grant_deletes_under_the_folder_and_not_the_folder() {
    let (_dir, path, sid) = folder();
    apply(&sid, &grant(&path, Access::Write)).unwrap();
    let held = read(&path).entries_of(sid.0);
    let spread = SUB_CONTAINERS_AND_OBJECTS_INHERIT;
    assert!(
        held.iter()
            .any(|&(mask, bits)| mask & WRITE_HERE == WRITE_HERE && bits == spread),
        "{held:x?}"
    );
    assert!(
        held.iter()
            .any(|&(mask, bits)| mask & DELETE != 0 && bits == spread | INHERIT_ONLY_ACE),
        "{held:x?}"
    );
    for (mask, bits) in &held {
        assert!(
            bits & INHERIT_ONLY_ACE != 0 || mask & DELETE == 0,
            "the folder itself may be deleted: {held:x?}"
        );
    }
}

/// A folder already granted is not touched again: no second entry.
#[test]
fn a_folder_is_granted_once_across_runs() {
    let (_dir, path, sid) = folder();
    apply(&sid, &grant(&path, Access::Read)).unwrap();
    let first = read(&path).entries_of(sid.0);
    apply(&sid, &grant(&path, Access::Read)).unwrap();
    assert_eq!(read(&path).entries_of(sid.0), first);
    assert!(
        matches!(first[..], [(mask, SUB_CONTAINERS_AND_OBJECTS_INHERIT)] if mask & READ == READ),
        "{first:x?}"
    );
}

/// Item 10: a folder whose access list inherits nothing from its parent
/// keeps it so, and one that inherits keeps inheriting.
#[test]
fn a_grant_keeps_whether_the_folder_inherits() {
    let (_dir, path, sid) = folder();
    let protected = path.join("protected");
    std::fs::create_dir(&protected).unwrap();
    let name = wide(protected.as_os_str());
    let before = Dacl::read(&name).unwrap();
    assert_eq!(set_dacl(&name, before.list, true), 0);
    assert!(read(&protected).protected);
    apply(&sid, &grant(&protected, Access::Read)).unwrap();
    assert!(read(&protected).protected, "made to inherit");
    let open = path.join("open");
    std::fs::create_dir(&open).unwrap();
    assert!(!read(&open).protected);
    apply(&sid, &grant(&open, Access::Write)).unwrap();
    assert!(!read(&open).protected, "made to inherit nothing");
}

/// A link under a folder refuses its first grant, and the folder is left
/// untouched. Making the link needs the right to (Developer Mode or an
/// administrator); without it the test says so and passes.
#[test]
fn a_link_under_a_folder_refuses_its_first_grant() {
    let (_dir, path, sid) = folder();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir(path.join("deep")).unwrap();
    let link = path.join("deep").join("out");
    if let Err(error) = std::os::windows::fs::symlink_dir(outside.path(), &link) {
        eprintln!("skipped: no link made: {error}");
        return;
    }
    let result = apply(&sid, &grant(&path, Access::Read));
    assert!(
        matches!(result, Err(WorkerProblem::LinkedFolder { .. })),
        "{result:?}"
    );
    assert!(read(&path).entries_of(sid.0).is_empty(), "granted anyway");
}
