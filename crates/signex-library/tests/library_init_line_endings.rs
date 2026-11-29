//! An ordinary library repository commits each file as the bytes on disk
//! even when the user's global git config converts line endings (#2343).
//! This binary holds one test, because it points libgit2's global config at
//! a file of its own.

#![cfg(feature = "local-git")]

use std::path::Path;

use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};

const GIT: LibraryInitOptions = LibraryInitOptions {
    enable_git: true,
    use_lfs: false,
};

fn manifest() -> SnxlibManifest {
    SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "Lib".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    }
}

fn changed_paths(root: &Path) -> Vec<String> {
    let repo = git2::Repository::open(root).unwrap();
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).include_ignored(false);
    let statuses = repo.statuses(Some(&mut options)).unwrap();
    statuses
        .iter()
        .filter(|entry| entry.status() != git2::Status::CURRENT)
        .filter_map(|entry| entry.path().ok().map(str::to_owned))
        .collect()
}

fn head_blob(root: &Path, name: &str) -> Vec<u8> {
    let repo = git2::Repository::open(root).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let entry = tree.get_path(Path::new(name)).unwrap();
    repo.find_blob(entry.id()).unwrap().content().to_vec()
}

fn local(root: &Path, key: &str) -> Option<String> {
    git2::Repository::open(root)
        .unwrap()
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap()
        .get_string(key)
        .ok()
}

#[test]
fn a_new_library_commits_its_bytes_under_a_global_autocrlf() {
    let config = tempfile::tempdir().unwrap();
    std::fs::write(
        config.path().join(".gitconfig"),
        "[user]\n\tname = Signex Test\n\temail = test@example.org\n[core]\n\tautocrlf = true\n",
    )
    .unwrap();
    // SAFETY: this binary holds a single test, so nothing races libgit2's
    // global search-path writes.
    unsafe {
        for level in [
            git2::ConfigLevel::System,
            git2::ConfigLevel::XDG,
            git2::ConfigLevel::ProgramData,
        ] {
            git2::opts::set_search_path(level, tempfile::tempdir().unwrap().path()).unwrap();
        }
        git2::opts::set_search_path(git2::ConfigLevel::Global, config.path()).unwrap();
    }

    // A new library in a folder whose `.gitignore` has CRLF line ends.
    let fresh = tempfile::tempdir().unwrap();
    std::fs::write(fresh.path().join(".gitignore"), "mine\r\n").unwrap();
    drop(LocalGitAdapter::init(fresh.path().join("Lib.snxlib"), manifest(), GIT).unwrap());
    assert_eq!(changed_paths(fresh.path()), Vec::<String>::new());
    for name in ["Lib.snxlib", ".gitignore", ".gitattributes"] {
        assert_eq!(
            head_blob(fresh.path(), name),
            std::fs::read(fresh.path().join(name)).unwrap(),
            "{name}"
        );
    }
    assert_eq!(
        local(fresh.path(), "core.autocrlf").as_deref(),
        Some("false")
    );

    // A library an older build made, checked out under that conversion: the
    // open adds the diff line only, so no converted file reads as changed.
    let older = tempfile::tempdir().unwrap();
    let file = older.path().join("Lib.snxlib");
    let plain = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    drop(LocalGitAdapter::init(&file, manifest(), plain).unwrap());
    let repo = git2::Repository::init(older.path()).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("Lib.snxlib")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let who = git2::Signature::now("Signex Test", "test@example.org").unwrap();
    repo.commit(Some("HEAD"), &who, &who, "older", &tree, &[])
        .unwrap();
    drop(LocalGitAdapter::open(&file).unwrap());
    let info =
        std::fs::read_to_string(older.path().join(".git").join("info").join("attributes")).unwrap();
    assert_eq!(info, "*.snxfpt diff=snxfpt\n");
    assert_eq!(local(older.path(), "core.autocrlf"), None);
    assert!(!older.path().join(".gitattributes").exists());
    assert_eq!(changed_paths(older.path()), Vec::<String>::new());
}
