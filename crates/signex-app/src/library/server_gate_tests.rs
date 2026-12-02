//! A library-server library has no git repository, history or files beside
//! its library file, so the features built on them are told apart from a
//! local library's by state alone (#3425).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use signex_library::adapters::database::KeychainReadError;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use uuid::Uuid;

use super::database_mounts::{DatabaseOpenEnv, database_manifest_at};
use super::mount::prepare_database_mount;
use super::state::LibraryState;
use crate::app::CaseFold;

/// A loopback server answering every request with an empty JSON list.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            std::thread::spawn(move || {
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&chunk[..n]),
                    }
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                      Content-Length: 2\r\nConnection: close\r\n\r\n[]",
                );
            });
        }
    });
    url
}

fn manifest(name: &str, mode: LibraryMode) -> SnxlibManifest {
    SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: name.into(),
            description: None,
            ..Default::default()
        },
        mode,
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    }
}

fn no_token(_: &str) -> Result<String, KeychainReadError> {
    Err(KeychainReadError::NotFound)
}

fn trust_all(_: &str) -> bool {
    true
}

/// A name no other test's Messages lines carry.
pub(crate) fn unique_name(stem: &str) -> String {
    format!("{stem}{}", Uuid::now_v7().simple())
}

/// Mount a library-server library called `name` under `dir`, answered by a
/// loopback server. Returns its `.snxlib` file.
pub(crate) fn mount_server_library(library: &mut LibraryState, dir: &Path, name: &str) -> PathBuf {
    let file = dir.join(name).join(format!("{name}.snxlib"));
    let mode = LibraryMode::Database {
        url: server(),
        auth: String::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest(name, mode), options).expect("write the library file");
    let manifest = database_manifest_at(&file).expect("a Database library file");
    let env = DatabaseOpenEnv {
        keychain: &no_token,
        trusted: &trust_all,
        headless_trusted: None,
    };
    let prepared = prepare_database_mount(&file, manifest, &env).expect("the library mounts");
    library.mount_prepared(prepared).expect("mounted");
    file
}

/// Mount a local git library called `name` under `dir`. Returns its
/// `.snxlib` file.
pub(crate) fn mount_local_library(library: &mut LibraryState, dir: &Path, name: &str) -> PathBuf {
    signex_library::git_identity::test_identity::install();
    let file = dir.join(name).join(format!("{name}.snxlib"));
    let options = LibraryInitOptions {
        enable_git: true,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest(name, LibraryMode::default()), options)
        .expect("init a local library");
    library.open_library(file.clone()).expect("opened");
    file
}

#[test]
fn a_server_library_is_told_apart_from_a_local_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = LibraryState::default();
    let server = mount_server_library(&mut state, dir.path(), "Shared");
    let local = mount_local_library(&mut state, dir.path(), "Mine");
    assert!(state.is_server_library_at(&server));
    assert!(!state.is_server_library_at(&local));
    assert!(!state.is_server_library_at(&dir.path().join("Gone").join("Gone.snxlib")));
}

#[test]
fn the_file_a_save_goes_through_is_a_server_library_only_when_it_is_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = LibraryState::default();
    let server = mount_server_library(&mut state, dir.path(), "Shared");
    let local = mount_local_library(&mut state, dir.path(), "Mine");
    let fold = CaseFold::host_default();
    let beside = |library: &Path| library.parent().unwrap().join("symbols").join("a.snxsym");
    let owner = state
        .server_library_owning(&beside(&server), fold)
        .expect("the server library owns it");
    assert_eq!(owner.root, server);
    assert!(state.server_library_owning(&beside(&local), fold).is_none());
}

#[test]
fn no_commit_banner_or_held_back_report_is_kept_for_a_server_library() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = LibraryState::default();
    let server = mount_server_library(&mut state, dir.path(), "Shared");
    state.sync_uncommitted();
    assert!(state.uncommitted_in(&server).is_none());
    assert!(
        state.begin_commit_pending(&server).is_none(),
        "nothing pending: a Commit now has nothing to start"
    );
}

#[test]
fn a_server_library_cannot_receive_a_stock_copy_but_a_local_one_can() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = LibraryState::default();
    let server = mount_server_library(&mut state, dir.path(), "Shared");
    let local = mount_local_library(&mut state, dir.path(), "Mine");
    assert!(!state.can_receive_stock_copy(&server));
    assert!(state.can_receive_stock_copy(&local));
}
