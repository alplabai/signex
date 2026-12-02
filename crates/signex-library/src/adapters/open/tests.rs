//! Routing a `.snxlib` open by its mode; a server library never opens locally.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use uuid::Uuid;

use super::*;
use crate::adapters::database::KeychainReadError;
use crate::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use crate::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use crate::manifest::{UsersConfig, WorkflowConfig};

const SECRET: &str = "s3cret-token";

fn manifest(mode: LibraryMode) -> SnxlibManifest {
    SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "L".into(),
            description: None,
            ..Default::default()
        },
        mode,
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    }
}

fn database_mode(url: &str, auth: &str) -> LibraryMode {
    LibraryMode::Database {
        url: url.into(),
        auth: auth.into(),
    }
}

/// Writes a library file of `mode` into `dir` without any Git scaffolding.
fn library_file(dir: &Path, mode: LibraryMode) -> PathBuf {
    let file = dir.join("L").join("L.snxlib");
    let opts = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest(mode), opts).expect("init a library file");
    file
}

fn no_keychain(_: &str) -> Result<String, KeychainReadError> {
    Err(KeychainReadError::Unavailable)
}

fn distrust_all(_: &str) -> bool {
    false
}

/// A loopback server that answers one request with an empty table list.
fn one_shot_server() -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a client");
        let mut seen = Vec::new();
        let mut chunk = [0u8; 1024];
        while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut chunk).expect("read the request");
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&chunk[..n]);
        }
        stream
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                  Content-Length: 2\r\nConnection: close\r\n\r\n[]",
            )
            .expect("write the reply");
    });
    (url, handle)
}

#[test]
fn the_mode_of_a_file_is_peeked_without_connecting() {
    let dir = tempfile::tempdir().unwrap();
    let local = library_file(&dir.path().join("a"), LibraryMode::LocalGit);
    // Port 1 has no server: a peek that connected would fail.
    let remote = library_file(
        &dir.path().join("b"),
        database_mode("http://127.0.0.1:1", ""),
    );
    assert_eq!(peek_library_mode(&local).unwrap(), LibraryKind::LocalGit);
    assert_eq!(peek_library_mode(&remote).unwrap(), LibraryKind::Database);
}

#[test]
fn peeking_a_missing_file_says_it_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let err = peek_library_mode(&dir.path().join("gone.snxlib")).unwrap_err();
    assert!(
        matches!(err, LibraryError::LibraryFileMissing { .. }),
        "{err}"
    );
}

#[test]
fn a_local_git_file_opens_as_a_local_adapter() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(dir.path(), LibraryMode::LocalGit);
    let adapter = open_for_read(&file, &no_keychain, &distrust_all).expect("a local library opens");
    assert_eq!(adapter.library_file_path(), Some(file.as_path()));
    assert!(matches!(adapter.manifest().mode, LibraryMode::LocalGit));
}

#[test]
fn a_database_file_opens_as_a_database_adapter() {
    let (url, server) = one_shot_server();
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(dir.path(), database_mode(&url, "@signex-keychain:lab"));
    let account = crate::adapters::database::keychain_account(&url, "lab").unwrap();
    let store = move |asked: &str| {
        assert_eq!(
            asked, account,
            "the token is read under the server's account"
        );
        Ok(SECRET.to_string())
    };
    let asked_origin = std::cell::RefCell::new(String::new());
    let trust = |origin: &str| {
        *asked_origin.borrow_mut() = origin.to_string();
        true
    };
    let adapter = open_for_read(&file, &store, &trust).expect("a library server library opens");
    server.join().unwrap();
    assert_eq!(
        *asked_origin.borrow(),
        url,
        "trust is asked about the origin"
    );
    assert!(matches!(
        adapter.manifest().mode,
        LibraryMode::Database { .. }
    ));
    assert_eq!(
        adapter.library_file_path(),
        None,
        "a server library has no local file"
    );
}

#[test]
fn a_database_file_with_an_unreachable_server_is_an_error_not_a_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(dir.path(), database_mode("http://127.0.0.1:1", ""));
    let err = open_for_read(&file, &no_keychain, &|_| true)
        .err()
        .expect("an unreachable server must fail the open");
    assert!(err.to_string().contains("did not answer"), "{err}");
}

#[test]
fn a_database_file_with_no_keychain_entry_names_the_entry_and_not_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(
        dir.path(),
        database_mode("http://127.0.0.1:1", "@signex-keychain:lab"),
    );
    let other = crate::adapters::database::keychain_account("http://127.0.0.1:2", "lab").unwrap();
    let store = move |asked: &str| {
        if asked == other {
            Ok(SECRET.to_string())
        } else {
            Err(KeychainReadError::NotFound)
        }
    };
    let err = open_for_read(&file, &store, &|_| true)
        .err()
        .expect("a missing entry must fail the open");
    let msg = err.to_string();
    assert!(msg.contains("lab"), "{msg}");
    assert!(!msg.contains(SECRET), "{msg}");
}

#[test]
fn an_untrusted_origin_with_a_token_refuses_before_any_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    listener.set_nonblocking(true).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for auth in ["${env:SIGNEX_LG9_TOKEN}", "@signex-keychain:lab", SECRET] {
        let file = library_file(
            &dir.path().join(auth.len().to_string()),
            database_mode(&url, auth),
        );
        let never_read = |_: &str| -> Result<String, KeychainReadError> {
            panic!("the keychain is not read for an untrusted server")
        };
        let err = open_for_read(&file, &never_read, &|_| false)
            .err()
            .expect("an untrusted origin must refuse");
        let msg = err.to_string();
        assert!(msg.contains(&url), "names the origin: {msg}");
        assert!(msg.contains("not trusted yet"), "{msg}");
        assert!(!msg.contains(SECRET), "{msg}");
    }
    let connection = listener.accept();
    assert!(
        matches!(&connection, Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
        "no connection may be made to an untrusted server"
    );
}

#[test]
fn a_library_with_no_auth_still_needs_its_origin_trusted() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    listener.set_nonblocking(true).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(dir.path(), database_mode(&url, ""));
    let err = open_for_read(&file, &no_keychain, &|_| false)
        .err()
        .expect("an untrusted origin is refused even with no secret at stake");
    let msg = err.to_string();
    assert!(msg.contains(&url), "names the origin: {msg}");
    assert!(msg.contains("not trusted yet"), "{msg}");
    let connection = listener.accept();
    assert!(
        matches!(&connection, Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
        "no connection may be made to an untrusted server"
    );
}

#[test]
fn a_library_with_no_auth_opens_for_a_trusted_origin() {
    let (url, server) = one_shot_server();
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(dir.path(), database_mode(&url, ""));
    let adapter = open_for_read(&file, &no_keychain, &|_| true).expect("a trusted origin opens");
    server.join().unwrap();
    assert!(matches!(
        adapter.manifest().mode,
        LibraryMode::Database { .. }
    ));
}

#[test]
fn the_local_adapter_refuses_a_database_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(dir.path(), database_mode("http://127.0.0.1:1", ""));
    for (how, result) in [
        ("open", LocalGitAdapter::open(&file)),
        ("open_to_read", LocalGitAdapter::open_to_read(&file)),
    ] {
        let err = result.err().unwrap_or_else(|| panic!("{how} must refuse"));
        assert!(err.to_string().contains("library server"), "{how}: {err}");
    }
}

#[test]
fn recover_init_refuses_a_database_file_and_makes_no_repository() {
    let dir = tempfile::tempdir().unwrap();
    let file = library_file(dir.path(), database_mode("http://127.0.0.1:1", ""));
    let err = LocalGitAdapter::recover_init(&file).expect_err("recover_init must refuse");
    assert!(err.to_string().contains("library server"), "{err}");
    assert!(!file.parent().unwrap().join(".git").exists());
}
