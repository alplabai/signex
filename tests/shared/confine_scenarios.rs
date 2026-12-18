//! The confine scenarios both implementations run: `signex-io-platform-fs`'s
//! `Root` (`crates/signex-io-platform-fs/tests/scenarios.rs`) and the app's
//! frozen `confined_fs` copy
//! (`crates/signex-app/src/app/document_ids/confine_scenarios_tests.rs`).
//! Shared behaviour is checked by the same scenarios until the copy goes
//! (`docs/architecture/confine-freeze.md`; decided 2026-12-17, Hakan).
//!
//! This file sits outside every crate's source tree, so including it ties
//! neither crate to the other (`scripts/check_arch_guard.sh`, rule 9): it
//! holds only test contracts, fixtures and expectations, never an
//! implementation or a crate's private item.
//!
//! An outcome is compared at the level both give the same answer: a place
//! that is missing, a name that is taken, or a refusal. Where they differ by
//! design (a link at the name that stays inside, a dangling link on read, a
//! folder moved while held, a new file's claim), only the crate's own tests
//! hold the outcome.

use std::path::Path;

/// Nothing is at `path`, a link there counted as something: one
/// `symlink_metadata`, which neither follows a link nor hides an error
/// other than not-found.
fn absent(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(_) => false,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => panic!("{} could not be checked: {error}", path.display()),
    }
}

/// What a confined read or write answered, at the level both agree on.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    /// The file, or the folder a write lands in, is not there.
    Missing,
    /// A write that only creates found something at the name.
    Taken,
    /// Refused: outside, a link, not a file, over the cap, read-only.
    Refused,
}

/// One implementation under test.
pub(crate) trait Confined {
    fn read(&self, root: &Path, path: &Path, max_bytes: u64) -> Result<Vec<u8>, Seen>;
    /// `new`: only where nothing is; else replace. The folder must exist.
    fn write(&self, root: &Path, target: &Path, bytes: &[u8], new: bool) -> Result<(), Seen>;
}

/// One scenario run against an implementation.
type Scenario = fn(&dyn Confined);

/// Every scenario, by name.
pub(crate) const SCENARIOS: &[(&str, Scenario)] = &[
    ("read_inside", read_inside),
    ("read_missing", read_missing),
    ("read_outside", read_outside),
    ("read_cap", read_cap),
    ("replace_inside", replace_inside),
    ("write_missing_folder", write_missing_folder),
    ("new_never_replaces", new_never_replaces),
    ("write_outside", write_outside),
    ("write_read_only", write_read_only),
    #[cfg(unix)]
    ("link_folder_inside", link_folder_inside),
    #[cfg(unix)]
    ("link_out_of_root", link_out_of_root),
    #[cfg(unix)]
    ("dangling_link_write", dangling_link_write),
    #[cfg(unix)]
    ("link_inside_read", link_inside_read),
    #[cfg(unix)]
    ("fifo_read", fifo_read),
];

/// Run every scenario against `confined`.
pub(crate) fn run_all(confined: &dyn Confined) {
    for (name, scenario) in SCENARIOS {
        eprintln!("confine scenario: {name}");
        scenario(confined);
    }
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temp folder");
    std::fs::create_dir(dir.path().join("notebook")).expect("the folder is made");
    std::fs::write(dir.path().join("notebook/design.snxnbk"), "inside")
        .expect("the file is written");
    dir
}

fn read_inside(c: &dyn Confined) {
    let dir = project();
    let file = dir.path().join("notebook/design.snxnbk");
    assert_eq!(
        c.read(dir.path(), &file, 1024).expect("the read succeeds"),
        b"inside"
    );
}

fn read_missing(c: &dyn Confined) {
    let dir = project();
    let file = dir.path().join("notebook/gone.snxnbk");
    assert_eq!(c.read(dir.path(), &file, 1024), Err(Seen::Missing));
}

fn read_outside(c: &dyn Confined) {
    let dir = project();
    let outside = tempfile::tempdir().expect("a temp folder");
    let file = outside.path().join("secret.txt");
    std::fs::write(&file, "secret").expect("the file is written");
    assert_eq!(c.read(dir.path(), &file, 1024), Err(Seen::Refused));
}

fn read_cap(c: &dyn Confined) {
    let dir = project();
    let file = dir.path().join("a.bin");
    std::fs::write(&file, [7_u8; 10]).expect("the file is written");
    assert_eq!(
        c.read(dir.path(), &file, 10).expect("the read succeeds"),
        vec![7; 10]
    );
    assert_eq!(c.read(dir.path(), &file, 9), Err(Seen::Refused));
}

fn replace_inside(c: &dyn Confined) {
    let dir = project();
    let target = dir.path().join("notebook/design.snxnbk");
    c.write(dir.path(), &target, b"second", false)
        .expect("the write lands");
    assert_eq!(std::fs::read(&target).expect("the file reads"), b"second");
    assert_eq!(names(&dir.path().join("notebook")), ["design.snxnbk"]);
}

fn write_missing_folder(c: &dyn Confined) {
    let dir = project();
    let target = dir.path().join("gone/report.pdf");
    assert_eq!(
        c.write(dir.path(), &target, b"x", false),
        Err(Seen::Missing)
    );
    assert!(absent(&dir.path().join("gone")), "no folder made");
}

fn new_never_replaces(c: &dyn Confined) {
    let dir = project();
    let target = dir.path().join("notebook/out.pdf");
    c.write(dir.path(), &target, b"first", true)
        .expect("the write lands");
    assert_eq!(
        c.write(dir.path(), &target, b"second", true),
        Err(Seen::Taken)
    );
    assert_eq!(std::fs::read(&target).expect("the file reads"), b"first");
    assert_eq!(
        names(&dir.path().join("notebook")),
        ["design.snxnbk", "out.pdf"]
    );
}

fn write_outside(c: &dyn Confined) {
    let dir = project();
    let outside = tempfile::tempdir().expect("a temp folder");
    let target = outside.path().join("x.pdf");
    assert_eq!(
        c.write(dir.path(), &target, b"x", false),
        Err(Seen::Refused)
    );
    assert!(absent(&target));
}

fn write_read_only(c: &dyn Confined) {
    let dir = project();
    let file = dir.path().join("notebook/design.snxnbk");
    let mut permissions = std::fs::metadata(&file)
        .expect("the file stats")
        .permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions).expect("the mode is set");
    assert_eq!(c.write(dir.path(), &file, b"x", false), Err(Seen::Refused));
    assert_eq!(std::fs::read(&file).expect("the file reads"), b"inside");
}

/// A link to a folder inside the root is followed on read and write.
#[cfg(unix)]
fn link_folder_inside(c: &dyn Confined) {
    let dir = project();
    std::os::unix::fs::symlink(dir.path().join("notebook"), dir.path().join("alias"))
        .expect("the link is made");
    let through = dir.path().join("alias/design.snxnbk");
    assert_eq!(
        c.read(dir.path(), &through, 1024)
            .expect("the read succeeds"),
        b"inside"
    );
    c.write(dir.path(), &dir.path().join("alias/new.csv"), b"x", false)
        .expect("the write lands");
    assert_eq!(
        std::fs::read(dir.path().join("notebook/new.csv")).expect("the file reads"),
        b"x"
    );
}

/// A link at the name that leads out of the root: refused on read and
/// write, the file outside untouched, the link kept.
#[cfg(unix)]
fn link_out_of_root(c: &dyn Confined) {
    let dir = project();
    let outside = tempfile::tempdir().expect("a temp folder");
    let secret = outside.path().join("design.snxnbk");
    std::fs::write(&secret, "secret").expect("the file is written");
    let link = dir.path().join("notebook/out.snxnbk");
    std::os::unix::fs::symlink(&secret, &link).expect("the link is made");
    assert_eq!(c.read(dir.path(), &link, 1024), Err(Seen::Refused));
    assert_eq!(c.write(dir.path(), &link, b"x", false), Err(Seen::Refused));
    assert_eq!(std::fs::read(&secret).expect("the file reads"), b"secret");
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("the link stats")
            .file_type()
            .is_symlink()
    );
}

/// A dangling link at the name: a write is refused and creates nothing.
#[cfg(unix)]
fn dangling_link_write(c: &dyn Confined) {
    let dir = project();
    let pointee = dir.path().join("notebook/not-yet.snxnbk");
    let link = dir.path().join("notebook/dangling.snxnbk");
    std::os::unix::fs::symlink(&pointee, &link).expect("the link is made");
    assert_eq!(c.write(dir.path(), &link, b"x", false), Err(Seen::Refused));
    assert!(absent(&pointee));
}

/// A link at the name that leads to a file inside: a read follows it.
#[cfg(unix)]
fn link_inside_read(c: &dyn Confined) {
    let dir = project();
    let link = dir.path().join("alias.snxnbk");
    std::os::unix::fs::symlink(dir.path().join("notebook/design.snxnbk"), &link)
        .expect("the link is made");
    assert_eq!(
        c.read(dir.path(), &link, 1024).expect("the read succeeds"),
        b"inside"
    );
}

/// A FIFO at the name: refused without blocking.
#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    reason = "the scenario makes a FIFO with mkfifo"
)]
fn fifo_read(c: &dyn Confined) {
    let dir = project();
    let fifo = dir.path().join("notebook/pipe.snxnbk");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    assert_eq!(c.read(dir.path(), &fifo, 1024), Err(Seen::Refused));
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .expect("the folder lists")
        .map(|entry| {
            entry
                .expect("the folder entry reads")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}
