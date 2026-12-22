//! macOS: a bound project root holds its folder's volume until the project
//! closes (accepted, Hakan 2026-12-20): a normal eject waits for the close,
//! and a volume that vanishes while the project is open drops nothing the
//! app holds and closes no project. Measured on an APFS disk image
//! (`hdiutil`, no root needed).

use std::path::{Path, PathBuf};

use signex_io::WriteOutcome;

use super::{bound_root, configured, folder_key, loaded, save_into, settle};

/// An APFS disk image attached in a temp folder, force-detached when
/// dropped.
struct Volume {
    mount: PathBuf,
}

impl Volume {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test makes and attaches a disk image with hdiutil"
    )]
    fn attach(dir: &Path) -> Self {
        let image = dir.join("volume.dmg");
        let mount = dir.join("mount");
        std::fs::create_dir(&mount).expect("the mount folder is made");
        let made = std::process::Command::new("hdiutil")
            .args(["create", "-quiet", "-size", "16m", "-fs", "APFS"])
            .args(["-volname", "EJECT"])
            .arg(&image)
            .status()
            .expect("hdiutil runs");
        assert!(made.success(), "the image is made");
        let attached = std::process::Command::new("hdiutil")
            .args(["attach", "-quiet", "-nobrowse", "-mountpoint"])
            .arg(&mount)
            .arg(&image)
            .status()
            .expect("hdiutil runs");
        assert!(attached.success(), "the image is attached");
        Self { mount }
    }

    /// Detach the volume, forced or as a normal eject: whether it went.
    #[allow(
        clippy::disallowed_methods,
        reason = "the test detaches its disk image with hdiutil"
    )]
    fn detach(&self, forced: bool) -> bool {
        let mut detach = std::process::Command::new("hdiutil");
        detach.args(["detach", "-quiet"]);
        if forced {
            detach.arg("-force");
        }
        detach
            .arg(&self.mount)
            .status()
            .is_ok_and(|status| status.success())
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        let _gone = self.detach(true);
    }
}

/// A normal eject is refused while the project is open, and goes once the
/// project closes: the close lets the folder's handle go.
#[test]
fn an_open_project_holds_its_volume_until_it_closes() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let volume = Volume::attach(dir.path());
    let folder = volume.mount.join("project");
    std::fs::create_dir(&folder).expect("the project folder is made");
    let mut app = configured();
    let project = loaded(&mut app, &folder);
    let bind = app.bind_project_root(project, &folder);
    settle(&mut app, bind);
    assert_eq!(bound_root(&app, project), folder_key(&folder));

    assert!(!volume.detach(false), "an open project holds its volume");

    let release = app
        .release_project_root(project)
        .expect("a bound root releases");
    settle(&mut app, release);
    assert!(volume.detach(false), "the close lets the volume go");
}

/// A volume that vanishes under an open project keeps the project open
/// and its state in memory; a later save there fails with a reason, and
/// the close still settles.
#[test]
fn a_vanished_volume_keeps_the_project_and_fails_its_later_save() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let volume = Volume::attach(dir.path());
    let folder = volume.mount.join("project");
    std::fs::create_dir(&folder).expect("the project folder is made");
    let mut app = configured();
    let project = loaded(&mut app, &folder);
    let bind = app.bind_project_root(project, &folder);
    settle(&mut app, bind);

    assert!(volume.detach(true), "the volume is pulled");

    let kept = app.document_state.projects.iter().any(|p| p.id == project);
    assert!(kept, "no project is closed for it");
    assert_eq!(bound_root(&app, project), folder_key(&folder));
    let save = save_into(&app, project, &folder, "a.snxsch");
    assert!(matches!(save, WriteOutcome::Failed(_)), "{save:?}");
    let release = app
        .release_project_root(project)
        .expect("a bound root releases");
    settle(&mut app, release);
    assert_eq!(bound_root(&app, project), None);
}
