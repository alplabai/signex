//! #3443 on Unix (Linux and macOS): a file or folder swapped for a link
//! between the check and the open is refused.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::{Landing, check_read, check_write};

/// A project with `notebook/design.snxnbk`, and a folder outside it holding
/// a file of the same name.
struct Scene {
    project: tempfile::TempDir,
    outside: tempfile::TempDir,
}

impl Scene {
    fn new() -> Self {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("notebook")).unwrap();
        std::fs::write(project.path().join("notebook/design.snxnbk"), "inside").unwrap();
        std::fs::write(outside.path().join("design.snxnbk"), "secret").unwrap();
        Self { project, outside }
    }

    fn dir(&self) -> &Path {
        self.project.path()
    }

    fn file(&self) -> PathBuf {
        self.dir().join("notebook/design.snxnbk")
    }

    fn secret(&self) -> PathBuf {
        self.outside.path().join("design.snxnbk")
    }

    /// The project's `notebook/` folder swapped for a link to the folder
    /// outside.
    fn swap_folder_for_a_link(&self) {
        let folder = self.dir().join("notebook");
        std::fs::rename(&folder, self.dir().join("moved")).unwrap();
        symlink(self.outside.path(), &folder).unwrap();
    }

    /// The notebook file swapped for a link to the file outside.
    fn swap_file_for_a_link(&self) {
        std::fs::remove_file(self.file()).unwrap();
        symlink(self.secret(), self.file()).unwrap();
    }
}

#[test]
fn a_folder_swapped_for_a_link_after_the_check_is_not_read() {
    let scene = Scene::new();
    let checked = check_read(scene.dir(), &scene.file()).expect("inside at the check");

    scene.swap_folder_for_a_link();
    let read = checked.read(1024);

    assert!(read.is_err(), "read through the swapped folder: {read:?}");
}

#[test]
fn a_file_swapped_for_a_link_after_the_check_is_not_read() {
    let scene = Scene::new();
    let checked = check_read(scene.dir(), &scene.file()).expect("inside at the check");

    scene.swap_file_for_a_link();
    let read = checked.read(1024);

    assert!(read.is_err(), "read through the swapped file: {read:?}");
}

#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[test]
fn a_file_swapped_for_a_fifo_after_the_check_is_refused_without_blocking() {
    let scene = Scene::new();
    let checked = check_read(scene.dir(), &scene.file()).expect("inside at the check");

    std::fs::remove_file(scene.file()).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(scene.file())
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    let read = checked.read(1024);

    assert!(read.is_err(), "a FIFO read: {read:?}");
}

#[test]
fn a_write_into_a_folder_swapped_for_a_link_lands_nowhere() {
    let scene = Scene::new();
    let target = scene.dir().join("notebook/new.csv");
    let checked = check_write(scene.dir(), &target).expect("inside at the check");

    scene.swap_folder_for_a_link();
    let written = checked.write(b"planted", Landing::Replace);

    assert!(written.is_err(), "written through the swapped folder");
    assert!(!scene.outside.path().join("new.csv").exists());
    let left: Vec<_> = std::fs::read_dir(scene.outside.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["design.snxnbk"], "no file or temporary file outside");
}

#[test]
fn a_write_over_a_file_swapped_for_a_link_is_refused() {
    let scene = Scene::new();
    let checked = check_write(scene.dir(), &scene.file()).expect("inside at the check");

    scene.swap_file_for_a_link();
    let written = checked.write(b"planted", Landing::Replace);

    assert!(written.is_err(), "written over the swapped file");
    assert_eq!(std::fs::read(scene.secret()).unwrap(), b"secret");
    let link = std::fs::symlink_metadata(scene.file()).unwrap();
    assert!(link.file_type().is_symlink(), "the link is left as it was");
}

/// A link that stays inside the project still reads and writes: the check
/// resolves it and the handle confirms where it led.
#[test]
fn a_link_inside_the_project_is_still_followed() {
    let scene = Scene::new();
    symlink(scene.dir().join("notebook"), scene.dir().join("alias")).unwrap();
    let through = scene.dir().join("alias/design.snxnbk");

    let read = check_read(scene.dir(), &through).and_then(|checked| checked.read(1024));
    let written = check_write(scene.dir(), &scene.dir().join("alias/new.csv"))
        .and_then(|checked| checked.write(b"x", Landing::Replace));

    assert_eq!(read.expect("read"), b"inside");
    written.expect("written");
    assert_eq!(
        std::fs::read(scene.dir().join("notebook/new.csv")).unwrap(),
        b"x"
    );
}

/// #3886, decided: the path check (`confined_read`) lets through a place
/// that does not resolve now: not there, a link to nowhere outside, a link
/// loop. On Unix such a place cannot be opened either, by path or through
/// the handle-checked read, so nothing outside is read through it.
#[test]
fn a_place_that_does_not_resolve_passes_the_path_check_and_opens_nothing() {
    let scene = Scene::new();
    let dir = scene.dir();
    let missing = dir.join("notebook/missing.snxnbk");
    let dangling = dir.join("notebook/dangling.snxnbk");
    symlink(scene.outside.path().join("not-yet.snxnbk"), &dangling).unwrap();
    let looped = dir.join("notebook/loop.snxnbk");
    symlink(&looped, &looped).unwrap();

    for place in [&missing, &dangling, &looped] {
        let shown = place.display();
        assert_eq!(
            crate::app::document_ids::confined_read(dir, place),
            Ok(()),
            "{shown}"
        );
        assert!(std::fs::read(place).is_err(), "{shown} opens by path");
        assert!(
            super::read_file_in(Some(dir), place).is_err(),
            "{shown} opens through the handle"
        );
    }
}
