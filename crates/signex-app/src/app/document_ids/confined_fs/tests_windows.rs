//! #3443 on Windows: a folder swapped for a junction, or a file swapped for
//! a symbolic link, between the check and the open is refused.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use super::{Landing, check_read, check_write};

/// `mklink /J link target`; false when the system would not make it.
fn junction(link: &Path, target: &Path) -> bool {
    #[allow(
        clippy::disallowed_methods,
        reason = "a test makes a junction with the system's own tool"
    )]
    let mut command = std::process::Command::new("cmd");
    let status = command
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    matches!(status, Ok(status) if status.success())
}

/// A project with `notebook\design.snxnbk`, and a folder outside it
/// holding a file of the same name.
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

    /// The project's `notebook\` folder swapped for a junction to the
    /// folder outside; false when no junction could be made.
    fn swap_folder_for_a_junction(&self) -> bool {
        let folder = self.dir().join("notebook");
        std::fs::rename(&folder, self.dir().join("moved")).unwrap();
        junction(&folder, self.outside.path())
    }
}

#[test]
fn a_folder_swapped_for_a_junction_after_the_check_is_not_read() {
    let scene = Scene::new();
    let checked = check_read(scene.dir(), &scene.file()).expect("inside at the check");

    // `mklink /J` needs no privilege: a junction not made is a failure,
    // not a skip (#3443 review).
    assert!(scene.swap_folder_for_a_junction(), "mklink /J failed");
    let read = checked.read(1024);

    assert!(read.is_err(), "read through the junction: {read:?}");
}

#[test]
fn a_write_into_a_folder_swapped_for_a_junction_lands_nowhere() {
    let scene = Scene::new();
    let target = scene.dir().join("notebook/new.csv");
    let checked = check_write(scene.dir(), &target).expect("inside at the check");

    assert!(scene.swap_folder_for_a_junction(), "mklink /J failed");
    let written = checked.write(b"planted", Landing::Replace);

    assert!(written.is_err(), "written through the junction");
    let left: Vec<_> = std::fs::read_dir(scene.outside.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["design.snxnbk"], "no file or temporary file outside");
}

/// A symbolic link needs a privilege (or Developer Mode) on Windows; the
/// test is skipped where it cannot be made.
#[test]
fn a_file_swapped_for_a_symbolic_link_after_the_check_is_refused() {
    let scene = Scene::new();
    let checked = check_read(scene.dir(), &scene.file()).expect("inside at the check");
    let for_write = check_write(scene.dir(), &scene.file()).expect("inside at the check");

    std::fs::remove_file(scene.file()).unwrap();
    let secret = scene.outside.path().join("design.snxnbk");
    if let Err(error) = std::os::windows::fs::symlink_file(&secret, scene.file()) {
        eprintln!("skipped: no symbolic link could be made: {error}");
        return;
    }
    let read = checked.read(1024);
    let written = for_write.write(b"planted", Landing::Replace);

    assert!(read.is_err(), "read through the link: {read:?}");
    assert!(written.is_err(), "written over the link");
    assert_eq!(std::fs::read(&secret).unwrap(), b"secret");
}

/// A held folder cannot be renamed while a confined write holds it.
#[test]
fn a_folder_held_by_a_confined_write_cannot_be_renamed() {
    let scene = Scene::new();
    let root = super::Root::open(scene.dir()).unwrap();
    let held = super::imp::open_folder(&root, &scene.dir().join("notebook")).unwrap();

    let renamed = std::fs::rename(scene.dir().join("notebook"), scene.dir().join("moved"));

    assert!(renamed.is_err(), "the folder moved while it was held");
    drop(held);
}
