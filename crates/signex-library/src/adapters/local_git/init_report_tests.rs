//! #3830: a library's version-control setup reports the Git LFS rules it
//! skipped because `.gitattributes` is not a regular file, so the app can
//! say so in Messages.

use super::{InitReport, LibraryInitOptions, LocalGitAdapter};

const LFS: LibraryInitOptions = LibraryInitOptions {
    enable_git: true,
    use_lfs: true,
};

fn manifest() -> crate::library_file::SnxlibManifest {
    crate::library_file::SnxlibManifest {
        format: crate::library_file::FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: crate::library_file::LibrarySection {
            name: "lib".into(),
            description: None,
            ..Default::default()
        },
        mode: crate::manifest::LibraryMode::default(),
        workflow: crate::manifest::WorkflowConfig::default(),
        users: crate::manifest::UsersConfig::default(),
        classes: Vec::new(),
    }
}

/// A regular `.gitattributes` gains the rules, and nothing is reported.
#[test]
fn a_regular_gitattributes_reports_nothing_skipped() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".gitattributes"), "* text=auto\n").unwrap();
    let file = dir.path().join("lib.snxlib");

    let (_, report) = LocalGitAdapter::init_reporting(&file, manifest(), LFS).expect("init");

    assert_eq!(report, InitReport::default());
}

/// A linked `.gitattributes` is left a link, and the skip is reported.
#[cfg(unix)]
#[test]
fn a_linked_gitattributes_is_reported_as_skipped_at_init() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("lib");
    std::fs::create_dir_all(&root).unwrap();
    let shared = dir.path().join("shared-attributes");
    std::fs::write(&shared, "* text=auto\n").unwrap();
    let link = root.join(".gitattributes");
    std::os::unix::fs::symlink(&shared, &link).unwrap();
    let file = root.join("lib.snxlib");

    let (_, report) = LocalGitAdapter::init_reporting(&file, manifest(), LFS).expect("init");

    assert!(report.lfs_rules_skipped);
    let meta = std::fs::symlink_metadata(&link).unwrap();
    assert!(meta.file_type().is_symlink(), "the link was replaced");
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), "* text=auto\n");
}

/// Finishing a library a failed init left behind reports the skip too.
#[cfg(unix)]
#[test]
fn a_linked_gitattributes_is_reported_as_skipped_when_init_is_completed() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("lib");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("lib.snxlib");
    LocalGitAdapter::init(&file, manifest(), LibraryInitOptions::default()).expect("plain");
    let shared = dir.path().join("shared-attributes");
    std::fs::write(&shared, "* text=auto\n").unwrap();
    std::os::unix::fs::symlink(&shared, root.join(".gitattributes")).unwrap();

    let report = LocalGitAdapter::complete_init(&file, LFS).expect("complete");

    assert!(report.lfs_rules_skipped);
}
