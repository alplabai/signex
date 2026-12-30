//! #4367: the picture files of a local library's symbols, under
//! `assets/images/`, travel with the library's git history: a store commits
//! them, Re-init commits them, and the uncommitted-changes check lists one
//! that is not committed. Real git2 repos in temp dirs.

#![cfg(feature = "local-git")]

use std::path::Path;
use std::sync::Arc;

use git2::Repository;
use signex_library::LibraryAdapter;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use uuid::Uuid;

const PICTURE: &str = "assets/images/abc.png";

fn manifest() -> SnxlibManifest {
    SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "lib".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    }
}

fn library(dir: &Path, enable_git: bool) -> LocalGitAdapter {
    signex_library::git_identity::test_identity::install();
    let options = LibraryInitOptions {
        enable_git,
        use_lfs: false,
    };
    LocalGitAdapter::init(dir.join("lib.snxlib"), manifest(), options).expect("library")
}

fn head_tracks(dir: &Path, name: &str) -> bool {
    let repo = Repository::open(dir).unwrap();
    let head = repo.head().unwrap().peel_to_commit().unwrap();
    head.tree().unwrap().get_path(Path::new(name)).is_ok()
}

#[test]
fn a_stored_picture_is_committed_and_reads_back_through_the_adapter() {
    let tmp = tempfile::tempdir().unwrap();
    let adapter = library(tmp.path(), true);
    let bytes: Arc<[u8]> = Arc::from(&b"picture"[..]);
    adapter
        .store_pictures(&[(PICTURE.to_string(), bytes)], "store picture")
        .expect("stored");
    assert!(head_tracks(tmp.path(), PICTURE));
    assert_eq!(adapter.read_picture(PICTURE).unwrap(), b"picture");

    let other: Arc<[u8]> = Arc::from(&b"another"[..]);
    let refused = adapter.store_pictures(&[(PICTURE.to_string(), other)], "replace");
    assert!(refused.is_err(), "another picture at the path: {refused:?}");
    assert_eq!(adapter.read_picture(PICTURE).unwrap(), b"picture");
}

#[test]
fn re_init_commits_the_symbols_pictures() {
    let tmp = tempfile::tempdir().unwrap();
    drop(library(tmp.path(), false));
    std::fs::create_dir_all(tmp.path().join("assets/images")).unwrap();
    std::fs::write(tmp.path().join(PICTURE), "picture").unwrap();

    LocalGitAdapter::recover_init(tmp.path().join("lib.snxlib")).expect("re-init");

    assert!(head_tracks(tmp.path(), PICTURE));
}

#[test]
fn an_uncommitted_picture_is_listed_when_the_library_opens() {
    let tmp = tempfile::tempdir().unwrap();
    drop(library(tmp.path(), true));
    std::fs::create_dir_all(tmp.path().join("assets/images")).unwrap();
    std::fs::write(tmp.path().join(PICTURE), "picture").unwrap();

    let adapter = LocalGitAdapter::open(tmp.path().join("lib.snxlib")).expect("open");
    let pending = adapter
        .uncommitted_changes()
        .expect("something uncommitted");
    assert!(
        pending.paths.iter().any(|path| path == PICTURE),
        "{:?}",
        pending.paths
    );
}
