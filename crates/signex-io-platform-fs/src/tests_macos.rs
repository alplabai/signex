//! macOS: a volume that does not say its object ids persist binds no root,
//! measured on a real FAT32 disk image (`hdiutil`, no root needed).

use std::path::{Path, PathBuf};

use crate::{ConfineError, Root};

/// A disk image attached at a folder, detached when dropped.
struct Attached {
    mount: PathBuf,
}

impl Attached {
    /// Make a small image of file system `fs` in `dir` and attach it there.
    #[allow(
        clippy::disallowed_methods,
        reason = "the test makes and attaches a disk image with hdiutil"
    )]
    fn new(dir: &Path, fs: &str) -> Self {
        let image = dir.join("volume.dmg");
        let mount = dir.join("mount");
        std::fs::create_dir(&mount).expect("the mount folder is made");
        let made = std::process::Command::new("hdiutil")
            .args([
                // FAT32 needs at least about 33 MB.
                "create", "-quiet", "-size", "64m", "-fs", fs, "-volname", "CONFINE",
            ])
            .arg(&image)
            .status()
            .expect("hdiutil runs");
        assert!(made.success(), "the {fs} image is made");
        let attached = std::process::Command::new("hdiutil")
            .args(["attach", "-quiet", "-nobrowse", "-mountpoint"])
            .arg(&mount)
            .arg(&image)
            .status()
            .expect("hdiutil runs");
        assert!(attached.success(), "the {fs} image is attached");
        Self { mount }
    }
}

impl Drop for Attached {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test detaches its disk image with hdiutil"
    )]
    fn drop(&mut self) {
        let _detached = std::process::Command::new("hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(&self.mount)
            .status();
    }
}

/// FAT32 reports `VOL_CAP_FMT_PERSISTENTOBJECTIDS` clear: a folder removed
/// and made again there was measured to get the same inode while the old
/// one was held, so a root there is refused, typed apart from IO errors.
#[test]
fn a_fat32_volume_binds_no_root() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let volume = Attached::new(dir.path(), "MS-DOS FAT32");
    let folder = volume.mount.join("project");
    std::fs::create_dir(&folder).expect("the folder is made");

    let opened = Root::open(&folder).map(drop);

    assert!(
        matches!(opened, Err(ConfineError::NoStableIdentity)),
        "{opened:?}"
    );
}

/// The capability is read on the volume, not assumed: the temp folder's
/// own volume (APFS on current macOS) binds.
#[test]
fn a_volume_with_persistent_object_ids_binds() {
    let dir = tempfile::tempdir().expect("a temp folder");
    Root::open(dir.path()).expect("the root opens");
}

/// Only a query the volume does not support (`ENOTSUP`, `EINVAL`) is
/// `NoStableIdentity`; another failure keeps its kind and cause, so a
/// transient error is never taken for an unsupported volume.
#[test]
fn only_an_unsupported_capability_query_is_no_stable_identity() {
    use crate::macos_volume::decide;
    let failed = |code| decide(Err(std::io::Error::from_raw_os_error(code)));
    assert!(matches!(
        failed(libc::ENOTSUP),
        Err(ConfineError::NoStableIdentity)
    ));
    assert!(matches!(
        failed(libc::EINVAL),
        Err(ConfineError::NoStableIdentity)
    ));
    assert!(matches!(failed(libc::EIO), Err(ConfineError::Io(_))));
    assert!(matches!(failed(libc::EBUSY), Err(ConfineError::Busy(_))));
    assert!(matches!(
        failed(libc::EACCES),
        Err(ConfineError::PermissionNeeded(_))
    ));
    assert!(matches!(
        decide(Ok((1, 0))),
        Err(ConfineError::NoStableIdentity)
    ));
    assert!(decide(Ok((1, 1))).is_ok());
}
