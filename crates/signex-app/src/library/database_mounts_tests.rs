//! Opening a library-server library in the app: it mounts as a
//! `DatabaseAdapter`, a server that does not answer or a keychain entry that
//! is missing fails the mount with a reason, and an origin the user has not
//! confirmed is never contacted.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use signex_library::LibraryError;
use signex_library::adapters::database::KeychainReadError;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use uuid::Uuid;

use super::database_mounts::{
    DatabaseMounts, DatabaseOpenEnv, database_manifest_at, origin_of, unconfirmed_origin_of,
};
use super::mount::{PreparedAdapter, prepare_database_mount, prepare_mount};
use super::state::LibraryState;

const SECRET: &str = "s3cret-token-value";

/// A loopback server answering every request with an empty JSON list, and how
/// many requests it has seen.
pub(crate) fn server() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let counter = Arc::clone(&counter);
            std::thread::spawn(move || {
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&chunk[..n]),
                    }
                }
                counter.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                      Content-Length: 2\r\nConnection: close\r\n\r\n[]",
                );
            });
        }
    });
    (url, seen)
}

/// A Database-mode `.snxlib` file under `dir`, and the library id it names.
pub(crate) fn database_file(dir: &Path, url: &str, auth: &str) -> (PathBuf, Uuid) {
    let library_id = Uuid::now_v7();
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id,
        library: LibrarySection {
            name: "Shared".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::Database {
            url: url.into(),
            auth: auth.into(),
        },
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let file = dir.join("Shared").join("Shared.snxlib");
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest, options).expect("write the library file");
    (file, library_id)
}

fn token_reader(_: &str) -> Result<String, KeychainReadError> {
    Ok(SECRET.into())
}

fn empty_keychain(_: &str) -> Result<String, KeychainReadError> {
    Err(KeychainReadError::NotFound)
}

fn trust_all(_: &str) -> bool {
    true
}

fn trust_none(_: &str) -> bool {
    false
}

fn prepare(
    file: &Path,
    keychain: &dyn Fn(&str) -> Result<String, KeychainReadError>,
    trusted: &dyn Fn(&str) -> bool,
) -> Result<super::mount::PreparedMount, LibraryError> {
    let manifest = database_manifest_at(file).expect("a Database library file");
    let env = DatabaseOpenEnv {
        keychain,
        trusted,
        headless_trusted: None,
    };
    prepare_database_mount(file, manifest, &env)
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(next).expect("read dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_database_library_opens_as_a_database_adapter() {
    let dir = tempfile::tempdir().unwrap();
    let (url, _seen) = server();
    let (file, library_id) = database_file(dir.path(), &url, "@signex-keychain:team");
    let before = files_under(dir.path());

    let prepared = prepare(&file, &token_reader, &trust_all).expect("the library mounts");
    assert!(matches!(prepared.adapter, PreparedAdapter::Database(_)));
    assert_eq!(prepared.entry.library_id, library_id);

    let mut state = LibraryState::default();
    state.mount_prepared(prepared).expect("mounted");
    assert!(state.database.is_database(&state.set, library_id));
    assert!(state.set.get(library_id).is_some());
    assert_eq!(files_under(dir.path()), before, "no local copy is written");
}

#[test]
fn the_external_edit_poll_skips_a_database_library() {
    let dir = tempfile::tempdir().unwrap();
    let (url, _seen) = server();
    let (file, _) = database_file(dir.path(), &url, "");
    let mut state = LibraryState::default();
    state
        .mount_prepared(prepare(&file, &empty_keychain, &trust_all).expect("mounts"))
        .expect("mounted");
    assert_eq!(state.open_libraries.len(), 1);
    assert!(state.watched_libraries().is_empty());
}

#[test]
fn an_unreachable_server_fails_the_mount_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    // Nothing listens on port 1.
    let (file, _) = database_file(dir.path(), "http://127.0.0.1:1", "");
    let error = prepare(&file, &empty_keychain, &trust_all)
        .err()
        .expect("the mount fails");
    assert!(error.to_string().contains("did not answer"), "{error}");
    let state = LibraryState::default();
    assert!(state.open_libraries.is_empty());
    assert!(state.database.adapter_of(&state.set, Uuid::nil()).is_none());
}

#[test]
fn a_missing_keychain_entry_names_the_entry_and_never_a_token() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (file, _) = database_file(dir.path(), &url, "@signex-keychain:team");
    let error = prepare(&file, &empty_keychain, &trust_all)
        .err()
        .expect("the mount fails");
    let text = error.to_string();
    assert!(text.contains("team"), "{text}");
    assert!(!text.contains(SECRET), "{text}");
    assert_eq!(seen.load(Ordering::SeqCst), 0, "no request without a token");
}

#[test]
fn an_unconfirmed_origin_is_never_contacted() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (file, _) = database_file(dir.path(), &url, "@signex-keychain:team");
    let error = prepare(&file, &token_reader, &trust_none)
        .err()
        .expect("the mount is refused");
    assert_eq!(
        unconfirmed_origin_of(&error),
        Some(origin_of(&url).unwrap())
    );
    assert!(!error.to_string().contains(SECRET));
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[test]
fn the_production_open_asks_for_an_origin_the_settings_do_not_list() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (file, _) = database_file(dir.path(), &url, "@signex-keychain:team");
    let error = prepare_mount(&file).err().expect("refused until confirmed");
    assert_eq!(
        unconfirmed_origin_of(&error),
        Some(origin_of(&url).unwrap())
    );
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[test]
fn the_first_open_asks_once_per_origin() {
    let mut mounts = DatabaseMounts::default();
    assert!(mounts.should_ask_to_confirm("https://a.example"));
    assert!(!mounts.should_ask_to_confirm("https://a.example"));
    assert!(mounts.should_ask_to_confirm("https://b.example"));
    mounts.origin_answered("https://a.example");
    assert!(mounts.should_ask_to_confirm("https://a.example"));
}

#[test]
fn the_origin_is_spelled_as_the_keychain_account_binds_it() {
    assert_eq!(
        origin_of("https://lib.example:8443/api/v1?x=1").unwrap(),
        "https://lib.example:8443"
    );
    assert!(origin_of("not a url").is_err());
}

#[test]
fn the_synchronous_open_refuses_a_database_library() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (file, _) = database_file(dir.path(), &url, "");
    let mut state = LibraryState::default();
    let error = state.open_library(file).expect_err("refused");
    assert!(error.to_string().contains("library server"), "{error}");
    assert!(state.open_libraries.is_empty());
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

fn keychain_must_not_be_read(_: &str) -> Result<String, KeychainReadError> {
    panic!("the keychain was read for a file that must be refused first");
}

#[test]
fn an_env_reference_is_refused_before_the_keychain_or_the_network() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    let (file, _) = database_file(dir.path(), &url, "${env:SIGNEX_TEAM_TOKEN}");
    // Even a confirmed origin does not open it.
    let error = prepare(&file, &keychain_must_not_be_read, &trust_all)
        .err()
        .expect("refused");
    let text = error.to_string();
    assert!(text.contains("environment variable"), "{text}");
    assert!(text.contains("@signex-keychain:NAME"), "{text}");
    assert!(!text.contains("SIGNEX_TEAM_TOKEN"), "{text}");
    assert_eq!(unconfirmed_origin_of(&error), None, "no confirmation asked");
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}

#[test]
fn a_keychain_file_still_needs_the_origin_confirmed_and_a_plain_token_too() {
    let dir = tempfile::tempdir().unwrap();
    let (url, seen) = server();
    for (name, auth) in [("k", "@signex-keychain:team"), ("p", SECRET), ("n", "")] {
        let (file, _) = database_file(&dir.path().join(name), &url, auth);
        let error = prepare(&file, &keychain_must_not_be_read, &trust_none)
            .err()
            .expect("unconfirmed");
        assert_eq!(
            unconfirmed_origin_of(&error),
            Some(origin_of(&url).unwrap()),
            "{name}: {error}"
        );
        assert!(!error.to_string().contains(SECRET));
    }
    assert_eq!(seen.load(Ordering::SeqCst), 0);
}
