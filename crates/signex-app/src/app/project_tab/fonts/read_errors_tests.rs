//! #3743: a listed font file that is too large or cannot be read is not
//! reported as missing; only a file that does not exist is.

use std::collections::HashSet;
use std::path::Path;

use signex_types::project::{
    FontEmbedding, MAX_PROJECT_FONT_BYTES, ProjectFontFamily, ProjectFontFile,
};

use super::load::{ProjectFontRead, ReadPlan, read_font_files};

const LISTED: &str = "assets/fonts/listed.ttf";

fn fonts() -> Vec<ProjectFontFamily> {
    vec![ProjectFontFamily {
        family: "House".into(),
        files: vec![ProjectFontFile {
            path: LISTED.into(),
            style: String::new(),
            embedding: FontEmbedding::Installable,
            unknown: Default::default(),
        }],
        license: None,
        unknown: Default::default(),
    }]
}

fn read(dir: &Path) -> ProjectFontRead {
    let fonts = fonts();
    let none = HashSet::new();
    let plan = ReadPlan {
        max_total_bytes: u64::MAX,
        ..ReadPlan::new(&fonts, &none, &|_| None)
    };
    read_font_files(dir, &plan, &|_| false)
}

fn folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::create_dir_all(dir.path().join("assets/fonts")).expect("fonts folder");
    dir
}

#[test]
fn a_file_over_the_cap_is_refused_with_a_warning_not_missing() {
    let dir = folder();
    let file = std::fs::File::create(dir.path().join(LISTED)).expect("a file");
    file.set_len(MAX_PROJECT_FONT_BYTES + 1)
        .expect("a sparse file");
    drop(file);

    let read = read(dir.path());
    assert!(read.missing.is_empty(), "{:?}", read.missing);
    assert_eq!(read.refused, [LISTED]);
    assert_eq!(read.warnings.len(), 1);
    assert_eq!(read.warnings[0].path, LISTED);
}

#[test]
fn a_file_that_does_not_exist_is_still_missing() {
    let dir = folder();
    let read = read(dir.path());
    assert_eq!(read.missing, [LISTED]);
    assert!(read.warnings.is_empty());
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_is_a_warning_not_missing() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder();
    let path = dir.path().join(LISTED);
    std::fs::write(&path, b"not a font").expect("a file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    if std::fs::read(&path).is_ok() {
        // Running as a user that reads anything: nothing to check.
        return;
    }

    let read = read(dir.path());
    assert!(read.missing.is_empty(), "{:?}", read.missing);
    assert_eq!(read.warnings.len(), 1);
    assert_eq!(read.warnings[0].path, LISTED);
}
