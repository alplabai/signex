//! #3750: a new library never writes over what is at its path.

use super::{LibraryInitOptions, LocalGitAdapter};

const PLAIN: LibraryInitOptions = LibraryInitOptions {
    enable_git: false,
    use_lfs: false,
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

/// A dangling link at the library's path reads as nothing there to
/// `exists()`; the init used to replace it with the new library file.
#[cfg(unix)]
#[test]
fn a_dangling_link_at_the_path_is_a_conflict_and_stays_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.snxlib");
    let gone = dir.path().join("elsewhere.snxlib");
    std::os::unix::fs::symlink(&gone, &file).unwrap();

    let init = LocalGitAdapter::init(&file, manifest(), PLAIN);

    assert!(
        matches!(init, Err(crate::adapter::LibraryError::Conflict(_))),
        "{:?}",
        init.err()
    );
    let meta = std::fs::symlink_metadata(&file).unwrap();
    assert!(meta.file_type().is_symlink(), "the link was replaced");
    assert!(!gone.exists(), "nothing was written through the link");
}

/// A new name still gets the library file.
#[test]
fn a_free_path_gets_the_library_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sub").join("lib.snxlib");

    LocalGitAdapter::init(&file, manifest(), PLAIN).expect("init");

    assert!(file.is_file());
}
