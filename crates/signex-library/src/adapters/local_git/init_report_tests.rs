//! #3830: after a library's version-control setup, the app can tell whether
//! the Git LFS rules were skipped because `.gitattributes` is not a regular
//! file, so it can say so in Messages.

use super::{LibraryInitOptions, LocalGitAdapter, lfs_rules_missing};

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

/// A regular `.gitattributes` gains the rules, so none is missing.
#[test]
fn a_regular_gitattributes_reports_nothing_skipped() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".gitattributes"), "* text=auto\n").unwrap();
    let file = dir.path().join("lib.snxlib");

    LocalGitAdapter::init(&file, manifest(), LFS).expect("init");

    assert!(!lfs_rules_missing(&file));
}

/// A regular file without the rules lacks them.
#[test]
fn a_gitattributes_without_the_rules_lacks_them() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".gitattributes"), "* text=auto\n").unwrap();

    assert!(lfs_rules_missing(&dir.path().join("lib.snxlib")));
}

/// A linked `.gitattributes` is left a link, and the rules read as missing.
#[cfg(unix)]
#[test]
fn a_linked_gitattributes_is_reported_as_skipped_at_init() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("lib");
    std::fs::create_dir_all(&root).unwrap();
    // The link's target carries every rule: a link is not read through.
    let shared = dir.path().join("shared-attributes");
    let rules: String = super::LFS_EXTENSIONS
        .iter()
        .map(|ext| format!("*.{ext} filter=lfs diff=lfs merge=lfs -text\n"))
        .collect();
    std::fs::write(&shared, &rules).unwrap();
    let link = root.join(".gitattributes");
    std::os::unix::fs::symlink(&shared, &link).unwrap();
    let file = root.join("lib.snxlib");

    LocalGitAdapter::init(&file, manifest(), LFS).expect("init");

    assert!(lfs_rules_missing(&file));
    let meta = std::fs::symlink_metadata(&link).unwrap();
    assert!(meta.file_type().is_symlink(), "the link was replaced");
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), rules);
}

/// Finishing a library a failed init left behind is seen the same way.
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

    LocalGitAdapter::complete_init(&file, LFS).expect("complete");

    assert!(lfs_rules_missing(&file));
}
