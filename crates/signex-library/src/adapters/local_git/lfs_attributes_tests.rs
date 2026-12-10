//! `ensure_lfs_attributes` writes a library's `.gitattributes` only where the
//! file it really is lies inside the library folder.

use std::path::{Path, PathBuf};

use crate::io_ports::{AttributesFile, Confined};

const RULES: &str = "filter=lfs";

/// A library folder, and a file beside it that the library does not own.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("lib");
    std::fs::create_dir_all(&root).expect("root");
    let outside = dir.path().join("shared-attributes");
    std::fs::write(&outside, "* text=auto\n").expect("write outside");
    Fixture {
        _dir: dir,
        root,
        outside,
    }
}

#[cfg(unix)]
fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .expect("meta")
        .file_type()
        .is_symlink()
}

#[cfg(unix)]
fn outside_is_untouched(f: &Fixture) {
    assert_eq!(
        std::fs::read_to_string(&f.outside).expect("read outside"),
        "* text=auto\n"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_gitattributes_stays_a_link_and_its_target_gains_the_rules() {
    let f = fixture();
    let target = f.root.join("shared-attributes");
    std::fs::write(&target, "* text=auto\n").expect("write target");
    let link = f.root.join(".gitattributes");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");

    let changed = super::helpers::ensure_lfs_attributes(&f.root).expect("ensure");

    assert!(changed);
    assert!(is_link(&link), "the link was replaced by a regular file");
    let text = std::fs::read_to_string(&target).expect("read target");
    assert!(text.contains(RULES), "{text}");
    assert!(text.contains("* text=auto"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_link_that_leaves_the_library_is_not_written_through() {
    let f = fixture();
    let link = f.root.join(".gitattributes");
    std::os::unix::fs::symlink(&f.outside, &link).expect("symlink");

    let changed = super::helpers::ensure_lfs_attributes(&f.root).expect("ensure");

    assert!(!changed);
    assert!(is_link(&link), "the link was replaced");
    outside_is_untouched(&f);
}

#[cfg(unix)]
#[test]
fn a_second_link_that_ends_outside_the_library_is_not_written_through() {
    let f = fixture();
    let hop = f.root.join("hop");
    std::os::unix::fs::symlink(&f.outside, &hop).expect("hop");
    let link = f.root.join(".gitattributes");
    std::os::unix::fs::symlink(&hop, &link).expect("symlink");

    let changed = super::helpers::ensure_lfs_attributes(&f.root).expect("ensure");

    assert!(!changed);
    assert!(is_link(&link), "the link was replaced");
    outside_is_untouched(&f);
}

#[cfg(unix)]
#[test]
fn a_link_that_climbs_out_with_dot_dot_is_not_written_through() {
    let f = fixture();
    let link = f.root.join(".gitattributes");
    std::os::unix::fs::symlink("../shared-attributes", &link).expect("symlink");

    let changed = super::helpers::ensure_lfs_attributes(&f.root).expect("ensure");

    assert!(!changed);
    assert!(is_link(&link), "the link was replaced");
    outside_is_untouched(&f);
}

#[cfg(unix)]
#[test]
fn a_dangling_link_is_left_a_link_and_nothing_is_made_at_its_target() {
    let f = fixture();
    let missing = f.root.join("not-there");
    let link = f.root.join(".gitattributes");
    std::os::unix::fs::symlink(&missing, &link).expect("symlink");

    let changed = super::helpers::ensure_lfs_attributes(&f.root).expect("ensure");

    assert!(!changed);
    assert!(is_link(&link), "the dangling link was replaced");
    assert!(!missing.exists(), "a file was made at the link's target");
}

#[test]
fn a_plain_gitattributes_gains_the_rules() {
    let f = fixture();
    let file = f.root.join(".gitattributes");
    std::fs::write(&file, "* text=auto\n").expect("write");

    let changed = super::helpers::ensure_lfs_attributes(&f.root).expect("ensure");

    assert!(changed);
    let text = std::fs::read_to_string(&file).expect("read");
    assert!(text.contains(RULES), "{text}");
}

/// A disk that sees the file inside the folder at the first look and refuses
/// it at the write: the file moved between the two.
struct MovedBeforeTheWrite;

impl AttributesFile for MovedBeforeTheWrite {
    fn confine(&self, _root: &Path, _path: &Path) -> std::io::Result<Confined> {
        Ok(Confined::Inside)
    }

    fn read_to_string(&self, path: &Path) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }

    fn write_confined(&self, _root: &Path, _path: &Path, _bytes: &[u8]) -> std::io::Result<bool> {
        Ok(false)
    }
}

#[test]
fn a_file_refused_at_write_time_is_reported_as_not_changed() {
    let f = fixture();
    let file = f.root.join(".gitattributes");
    std::fs::write(&file, "* text=auto\n").expect("write");

    let changed =
        super::helpers::ensure_lfs_attributes_with(&MovedBeforeTheWrite, &f.root).expect("ensure");

    assert!(!changed);
    assert_eq!(
        std::fs::read_to_string(&file).expect("read"),
        "* text=auto\n"
    );
}
